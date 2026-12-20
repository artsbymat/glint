export function preMarkdown(markdown, { page }) {
  if (page.slug !== "index") return markdown;
  return markdown.replace("by preMarkdown", "in plugin order");
}
