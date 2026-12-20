import { heading } from "./heading.mjs";

export function preMarkdown(markdown, { page, options }) {
  if (page.slug !== "index") return markdown;
  if (page.frontmatter.title !== "Hooks fixture" || page.pageType !== "content") {
    throw new Error("Expected the authored home note");
  }
  return markdown.replace("Heading placeholder", `${options.prefix} by preMarkdown`);
}

export function transformMarkdownAst(ast, { page }) {
  if (page.slug !== "index") return ast;
  const title = ast.children.find((node) => node.type === "heading");
  title.children[0].value += ` ${heading}`;
  ast.children.push({
    type: "paragraph",
    children: [
      { type: "text", value: "Searchable AST marker. " },
      {
        type: "link",
        url: "./target.md",
        children: [{ type: "text", value: "Added backlink" }],
      },
    ],
  });
  return ast;
}

export async function postMarkdown(html, { page }) {
  if (page.slug !== "index") return html;
  if (!html.includes("Transclusion body from the snippet.")) {
    throw new Error("Expected a resolved transclusion");
  }
  return `${html}<p id="html-only-hook">HTML-only annotation</p>`;
}
