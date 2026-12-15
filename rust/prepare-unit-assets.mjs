import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import sharp from "../packages/quartz/node_modules/sharp/dist/index.mjs";
import { render } from "../packages/quartz/node_modules/preact-render-to-string/dist/index.mjs";
import { CanvasFrame } from "../packages/quartz/node_modules/@quartz-community/canvas-page/dist/frames/index.js";
import { Darkmode } from "../packages/quartz/node_modules/@quartz-community/darkmode/dist/components/index.js";
import { ReaderMode } from "../packages/quartz/node_modules/@quartz-community/reader-mode/dist/components/index.js";
import { SyntaxHighlighting } from "../packages/quartz/node_modules/@quartz-community/syntax-highlighting/dist/index.js";

const image = readFileSync("packages/quartz/quartz/static/icon.png");
const png = await sharp(image).resize(48, 48).toFormat("png").toBuffer();
const icons = {};
for (const [name, component] of Object.entries({ darkmode: Darkmode, "reader-mode": ReaderMode })) {
  const button = component()({ cfg: { locale: "en-US" } });
  icons[name] = [].concat(button.props.children).map((svg) =>
    render(svg).replaceAll(svg.props["aria-label"], "@@label@@")
  );
}
const canvasToggle = render(CanvasFrame.render({
  componentData: {}, left: [], pageBody: () => null,
}).props.children[0]);
const layout = {
  canvasToggle,
  canvasCss: CanvasFrame.css,
  hash: createHash("sha256").update(image).digest("hex"),
  png: png.toString("base64"),
  icons,
};
writeFileSync("rust/layout-rs/assets.json", JSON.stringify(layout) + "\n");
const syntax = SyntaxHighlighting({ clipboard: true }).externalResources();
writeFileSync("rust/syntax-rs/assets.json", JSON.stringify(syntax) + "\n");
