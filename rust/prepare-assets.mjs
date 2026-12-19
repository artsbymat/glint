import { createHash } from "node:crypto";
import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const outDir = path.resolve(process.argv[2]);
const packDir = path.join(root, "rust/assets-pack");
const config = path.join(root, "packages/quartz/quartz.config.default.yaml");
function sha256(buf) {
  return createHash("sha256").update(buf).digest("hex");
}

function collectComponentAssets(dir, prefix = "") {
  const results = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const rel = prefix ? `${prefix}/${entry.name}` : entry.name;
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) {
      if (rel === "static/giscus" || rel === "static/fonts" || rel === "static/plugins") {
        continue;
      }
      if (rel.startsWith("static") && (entry.name === "scripts" || prefix === "")) {
        results.push(...collectComponentAssets(full, rel));
      }
      continue;
    }
    const isTopResource =
      /^(index|component)-[0-9a-f]{8}\.css$/.test(rel) ||
      /^(prescript|postscript)-[0-9a-f]{8}\.js$/.test(rel);
    const isStaticResource =
      /^static\/resource-(style|after)-[0-9a-f]{8}\.(css|js)$/.test(rel) ||
      /^static\/scripts\/script-\d+-[0-9a-f]{8}\.js$/.test(rel);
    if (isTopResource || isStaticResource) {
      results.push(rel);
    }
  }
  return results.sort();
}

if (!existsSync(outDir)) {
  throw new Error(`Missing baseline output at ${outDir}; run fixture replay first`);
}

const files = collectComponentAssets(outDir);
if (files.length === 0) {
  throw new Error("No compiled ComponentResources CSS/JS files found");
}

rmSync(path.join(packDir, "static"), { recursive: true, force: true });
for (const entry of existsSync(packDir) ? readdirSync(packDir) : []) {
  if (entry !== "fonts") {
    rmSync(path.join(packDir, entry), { recursive: true, force: true });
  }
}
mkdirSync(packDir, { recursive: true });

function classifyScript(text) {
  if (text.includes("short-permalink-copy")) return "core:generated-short-permalinks";
  if (text.includes("route-announcer")) return "core:spa";
  if (text.includes("__quartzSpa")) return "core:prefetch";
  if (text.includes("active-popover")) return "core:popover";
  if (text.includes("googletagmanager.com/gtag/js") || text.includes("const plausibleScript")) return "core:analytics";
  if (text.includes("graph-container")) return "plugin:graph";
  if (text.includes("search-container")) return "plugin:search";
  if (text.includes("explorer-content") || text.includes("explorer-list")) return "plugin:explorer";
  if (text.includes("giscus-frame")) return "plugin:comments";
  if (text.includes("canvas-container")) return "plugin:canvas-page";
  if (text.includes("bases-page")) return "plugin:bases-page";
  if (text.includes("encrypted-page-form")) return "plugin:encrypted-pages";
  if (text.includes("note-properties")) return "plugin:note-properties";
  if (text.includes("backlinks-list")) return "plugin:backlinks";
  if (text.includes('data-for="') || text.includes("toc-content") || text.includes("toc-list")) {
    return "plugin:table-of-contents";
  }
  return "core:unknown";
}

function classifyResourceAfter(text) {
  if (text.includes("katex.min.css")) return "plugin:latex";
  if (text.includes("obsidian-flavored-markdown/pele")) return "plugin:obsidian-flavored-markdown";
  if (text.includes("clipboard-button")) return "plugin:syntax-highlighting";
  if (text.includes("checkbox-toggle")) return "plugin:obsidian-flavored-markdown";
  if (text.includes("callout-fold")) return "plugin:obsidian-flavored-markdown";
  return "core:unknown";
}

function classifyResourceStyle(text) {
  if (text.includes("@layer quartz-fonts{") || text.startsWith("h1,h2,h3,h4,h5,h6{font-family:")) {
    return "plugin:fonts";
  }
  if (text.includes(".clipboard-button")) return "plugin:syntax-highlighting";
  if (text.includes(".text-highlight") || text.includes(".mermaid") || text.includes("tag-link")) {
    return "plugin:obsidian-flavored-markdown";
  }
  return "core:unknown";
}

const manifestFiles = {};
const named = {};
const scriptOwners = {};
const resourceAfterOwners = {};
const resourceStyleOwners = {};
for (let rel of files) {
  let raw = readFileSync(path.join(outDir, rel));
  if (/^component-[0-9a-f]{8}\.css$/.test(rel)) {
    // Backport Search 1.1.6's tablet dialog width to the pinned plugin.
    const original = raw.toString("utf8");
    const css = original.replace(
      "@media not (min-width:1200px){.search>.search-container>.search-space{width:90%",
      "@media (max-width:1200px){.search>.search-container>.search-space{width:90%",
    );
    if (css !== original) {
      raw = Buffer.from(css);
      rel = `component-${sha256(raw).slice(0, 8)}.css`;
    }
  }
  const dst = path.join(packDir, rel);
  mkdirSync(path.dirname(dst), { recursive: true });
  writeFileSync(dst, raw);
  manifestFiles[rel] = sha256(raw);
  if (/^index-[0-9a-f]{8}\.css$/.test(rel)) named["index.css"] = rel;
  if (/^component-[0-9a-f]{8}\.css$/.test(rel)) named["component.css"] = rel;
  if (/^prescript-[0-9a-f]{8}\.js$/.test(rel)) named["prescript.js"] = rel;
  if (/^postscript-[0-9a-f]{8}\.js$/.test(rel)) named["postscript.js"] = rel;
  if (rel.startsWith("static/scripts/")) scriptOwners[rel] = classifyScript(raw.toString("utf8"));
  if (rel.startsWith("static/resource-after-")) resourceAfterOwners[rel] = classifyResourceAfter(raw.toString("utf8"));
  if (rel.startsWith("static/resource-style-")) resourceStyleOwners[rel] = classifyResourceStyle(raw.toString("utf8"));
}

const html404Path = path.join(outDir, "404.html");
let resourceStyles = [];
let resourceAfter = [];
if (existsSync(html404Path)) {
  const html404 = readFileSync(html404Path, "utf8");
  resourceStyles = [
    ...html404.matchAll(/href="\/(static\/resource-style-[0-9a-f]{8}\.css)"/g),
  ].map((m) => m[1]);
  resourceAfter = [
    ...html404.matchAll(
      /<script src="\/(static\/resource-after-[0-9a-f]{8}\.js)" type="([^"]+)"/g,
    ),
  ].map((m) => ({ path: m[1], module: m[2] === "module" }));
}

const optionalStyles = {};
const optionalScripts = {};
const optionalFiles = {};
const { RecentNotes } = await import("../packages/quartz/node_modules/@quartz-community/recent-notes/dist/components/index.js");
const recentCss = RecentNotes().css;
if (recentCss) {
  const hash = sha256(recentCss);
  const rel = `optional/recent-notes-${hash.slice(0, 8)}.css`;
  mkdirSync(path.join(packDir, "optional"), { recursive: true });
  writeFileSync(path.join(packDir, rel), recentCss);
  optionalStyles["plugin:recent-notes"] = rel;
  optionalFiles[rel] = hash;
}

const manifest = {
  schema: "glint/assets-pack@2",
  configSha256: sha256(readFileSync(config)),
  overrides: {},
  named,
  prescriptOwners: ["plugin:darkmode", "plugin:reader-mode"],
  scriptOwners,
  resourceStyleOwners,
  resourceAfterOwners,
  optionalStyles,
  optionalScripts,
  optionalFiles,
  resourceStyles,
  resourceAfter,
  files: manifestFiles,
};

writeFileSync(path.join(packDir, "manifest.json"), JSON.stringify(manifest, null, 2) + "\n");
console.log(
  "assets-pack ready ->",
  files.length,
  "files +",
  Object.keys(optionalFiles).length,
  "optional assets",
);
