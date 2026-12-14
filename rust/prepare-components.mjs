// Maintainer-only: regenerate editable browser sources after refreshing the pack.
import { createRequire } from "node:module";
import { readFileSync, writeFileSync, mkdirSync } from "node:fs";
import { join } from "node:path";
import { createHash } from "node:crypto";
const require = createRequire(
  new URL("../packages/quartz/package.json", import.meta.url),
);
const esbuild = require("esbuild");
const prettier = require("prettier");
const root = join(import.meta.dirname, "..");
const pack = join(root, "rust/assets-pack");
const out = join(root, "rust/component-sources");
const manifest = JSON.parse(readFileSync(join(pack, "manifest.json")));
const license = (path) =>
  readFileSync(join(root, path), "utf8").replaceAll("\r\n", "\n").trimEnd();
const notice = [
  "packages/quartz/LICENSE.txt",
  "rust/paths-rs/github-slugger-LICENSE",
]
  .map(license)
  .join("\n\n");
function save(name, file, text) {
  if (name !== ".") text = "/*!\n" + notice + "\n*/\n" + text;
  mkdirSync(join(out, name), { recursive: true });
  writeFileSync(join(out, name, file), text);
}
const css = readFileSync(join(pack, manifest.named["component.css"]), "utf8");
const ranges = {};
let start = css.lastIndexOf("}");
for (const [name, marker] of Object.entries({
  breadcrumbs: ".breadcrumb-container{",
  "article-title": ".article-title{",
  "note-properties": ".note-properties{",
  "content-meta": ".content-meta{",
  "canvas-page": ".canvas-page{width:100%;max-width:none;",
  "page-title": ".page-title{",
  search: ".search{min-width:",
  darkmode: ".darkmode{",
  "reader-mode": ".readermode{",
  explorer: ".explorer{flex-direction:",
  graph: ".graph>h3{",
  "table-of-contents": ".toc{flex-direction:",
  backlinks: ".backlinks{flex-direction:",
  footer: "footer{text-align:",
  shared: "@media (max-width:600px){li.section-li>",
  "bases-page": ".bases-page{",
  "encrypted-pages": ".encrypted-page{",
}).reverse()) {
  const end = start;
  start = css.indexOf(marker);
  if (start < 0 || start >= end)
    throw Error("Missing CSS boundary for " + name);
  if (name === "shared") continue;
  ranges[name] = [start, end].map((i) => Buffer.byteLength(css.slice(0, i)));
  save(
    name,
    "style.scss",
    await prettier.format(css.slice(start, end), { parser: "css" }),
  );
}
save(
  ".",
  "styles.json",
  JSON.stringify(
    { hash: createHash("sha256").update(css).digest("hex"), ranges },
    null,
    2,
  ) + "\n",
);
for (const [name, factory] of Object.entries({
  darkmode: "Darkmode", "reader-mode": "ReaderMode", explorer: "Explorer",
  graph: "Graph", search: "Search",
})) {
  const { [factory]: component } = await import(
    `../packages/quartz/node_modules/@quartz-community/${name}/dist/components/index.js`
  );
  const { beforeDOMLoaded, afterDOMLoaded } = component({});
  const script = [beforeDOMLoaded ?? afterDOMLoaded].flat().join("\n");
  if (!script) throw Error(`Missing component script: ${name}`);
  save(name, "script.js", await prettier.format(script, { parser: "babel" }));
}
for (const [file, owner] of Object.entries(manifest.scriptOwners)) {
  if (!owner.startsWith("plugin:")) continue;
  const name = owner.slice(7);
  if (["explorer", "graph", "search"].includes(name)) continue;
  const script = readFileSync(join(pack, file), "utf8");
  save(name, "script.js", await prettier.format(script, { parser: "babel" }));
}
const vendor = esbuild.buildSync({
  absWorkingDir: root,
  stdin: { contents: 'export { default } from "flexsearch"', resolveDir: root },
  bundle: true,
  format: "esm",
  write: false,
  minify: true,
}).outputFiles[0].text;
const flexLicense = license("node_modules/flexsearch/LICENSE");
save(".", "flexsearch.js", "/*!\n" + flexLicense + "\n*/\n" + vendor);
save(".", "FlexSearch-LICENSE", flexLicense + "\n");
save(
  "recent-notes",
  "style.scss",
  await prettier.format(
    readFileSync(
      join(pack, manifest.optionalStyles["plugin:recent-notes"]),
      "utf8",
    ),
    { parser: "css" },
  ),
);
save(
  "tag-list",
  "style.scss",
  readFileSync(join(root, "rust/app/src/units/assets/tag-list.css")),
);
