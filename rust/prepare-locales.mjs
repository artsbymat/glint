import { ShortPermalink } from "../packages/quartz/node_modules/@quartz-community/short-permalinks/dist/components/index.js"
const shortPermalink = ShortPermalink({})
import { readdirSync, writeFileSync } from "node:fs"
const root = new URL("../packages/quartz/quartz/i18n/locales/", import.meta.url)
const labels = {}
for (const file of readdirSync(root).sort()) {
  if (!/^[a-z]{2}-[A-Z]{2}\.ts$/.test(file)) continue
  const locale = file.slice(0, -3)
  const { default: translation } = await import(new URL(file, root))
  const { components: c, pages: p } = translation
  const format = new Intl.DateTimeFormat(locale, {
    year: "numeric", month: "short", day: "2-digit",
  })
  const months = Array.from({ length: 12 }, (_, i) =>
    format.formatToParts(new Date(2025, locale === "fa-IR" ? i + 2 : i, 25)).map(({ type, value }) =>
      type === "year" ? "{y}" : type === "day" ? "{d}" : value
    ).join(""))
  const forms = fn => [1, 2, 12345].map(n =>
    fn({ count: n, minutes: n, remaining: n }).replace(String(n), "{}"))
  const button = shortPermalink({ cfg: { locale }, fileData: { slug: "example", shortPermalink: "example" } }).props.children[0].props
  labels[locale] = {
    dir: translation.direction ?? "ltr", months,
    copy: button["aria-label"], copied: button["data-copied"],
    desc: translation.propertyDefaults.description,
    footer: c.footer.createdWith, dark: c.themeToggle.darkMode, light: c.themeToggle.lightMode,
    reader: c.readerMode.title, toc: c.tableOfContents.title, backlinks: c.backlinks.title,
    original: c.transcludes.linkToOriginal, recent: c.recentNotes.title,
    remaining: forms(c.recentNotes.seeRemainingMore), minutes: forms(c.contentMeta.readingTime),
    rss: p.rss.lastFewNotes({ count: 10 }),
    ...p.error, folder: p.folderContent.folder, tag: p.tagContent.tag, tagIndex: p.tagContent.tagIndex,
    underFolder: forms(p.folderContent.itemsUnderFolder), underTag: forms(p.tagContent.itemsUnderTag),
    total: forms(p.tagContent.totalTags), first: p.tagContent.showingFirst({ count: 10 }),
  }
}
writeFileSync(new URL(".parity/default-assets/locales.json", import.meta.url), JSON.stringify(labels, null, 2) + "\n")
