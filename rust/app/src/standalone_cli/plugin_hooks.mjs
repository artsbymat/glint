// Each hook may also be async. The second argument contains page and options.
export function preMarkdown(markdown, { page }) {
  return markdown;
}

export function transformMarkdownAst(ast, { page }) {
  return ast;
}

export function postMarkdown(html, { page }) {
  return html;
}
