import { readdirSync, writeFileSync } from "node:fs";
import { render } from "../packages/quartz/node_modules/preact-render-to-string/dist/index.mjs";
const assets = {};
const locales = readdirSync("packages/quartz/quartz/i18n/locales")
  .filter(file => /^[a-z]{2}-[A-Z]{2}\.ts$/.test(file))
  .sort()
  .map(file => file.slice(0, -3));
for (const [kind, name] of Object.entries({
  explorer: "Explorer",
  graph: "Graph",
  search: "Search",
})) {
  const { [name]: component } = await import(
    `../packages/quartz/node_modules/@quartz-community/${kind}/dist/components/index.js`
  );
  const c = component({});
  assets[kind] = {};
  for (const locale of locales) {
    const { children, ...props } = c({ cfg: { locale } }).props;
    assets[kind][locale] = [
      props,
      render(children)
        .replace(/explorer-list-\d+/g, "explorer-list-@list@")
        .replace(/explorer-\d+/g, "explorer-@id@"),
    ];
  }
}
writeFileSync("rust/navigation-rs/assets.json", JSON.stringify(assets) + "\n");
