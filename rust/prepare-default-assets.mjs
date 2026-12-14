// Extract the stock browser assets separately from the fixture-specific pack.
import { createRequire } from "node:module"
import { readFileSync, writeFileSync } from "node:fs"
import { ShortPermalink } from "../packages/quartz/node_modules/@quartz-community/short-permalinks/dist/components/index.js"

const require = createRequire(new URL("../packages/quartz/package.json", import.meta.url))
const { transform, Features } = require("lightningcss")
const sass = require("sass")
const save = (name, data) => writeFileSync(new URL(".parity/default-assets/" + name, import.meta.url), data)
const css = (filename, source) => save(filename, transform({
  filename, code: Buffer.from(source), minify: true, include: Features.MediaQueries,
  targets: { safari: (15 << 16) | (6 << 8), ios_saf: (15 << 16) | (6 << 8),
    edge: 115 << 16, firefox: 102 << 16, chrome: 109 << 16 },
}).code)
const component = ShortPermalink({})
save("short-permalink.js", component.afterDOMLoaded)
css("short-permalink.css", component.css)
css("callouts.css", sass.compile("packages/quartz/quartz/styles/callouts.scss").css)
const emitter = readFileSync("packages/quartz/quartz/plugins/emitters/componentResources.ts","utf8")
const script = emitter.match(/afterDOMLoaded\.push\(`(\s*const plausibleScript = [^`]+)`\)/)?.[1]
const host = '${js(analytics.host ?? "https://plausible.io")}'
if (!script?.includes(host)) throw Error("Plausible script changed")
save("plausible.js", script.replace(host, '"https://plausible.io"').trimEnd() + "\n")
const google = emitter.match(/afterDOMLoaded\.push\(`(\s*const tagId = [^`]+)`\)/)?.[1]
const tag = '${js(analytics.tagId)}'
if (!google?.includes(tag)) throw Error("Google Analytics script changed")
save("google-analytics.js", google.replace(tag, '"QUARTZ_TAG_ID"').trimEnd() + "\n")
