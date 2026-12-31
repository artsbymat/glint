# Obsidian core Slides compatibility in Glint

## Plugin switch and customization

The built-in `slides` plugin is enabled by default. Setting `plugins.slides` to `false` disables slide processing, controls and assets for the site. While enabled, `components/slides/style.css` extends the player styles and `components/slides/script.js` replaces the built-in player. See [Present a Note](../../content/2%20Write/Present%20a%20Note.md) for the export commands.

## Publication and entry

| YAML property | Reading page | Presentation on entry |
| --- | --- | --- |
| `slides: true` | Show **Start presentation** | Start automatically |
| `slides: false` | Show **Start presentation** | Wait for the visitor to start |
| Property absent | Omit the button | Stay in reading mode |
| Property present with a non-boolean value | Omit the button and warn during build with the note path | Stay in reading mode |

Place the **Start presentation** button in the note header, below the title and metadata and before the Markdown body. Align it with the start of the article text on desktop and mobile. Use the same position for both boolean values.

Apply automatic start on direct page loads and internal navigation. Escape and the close control return to the reading page. Closing the presentation keeps reading mode active for that visit. The visitor can restart with the button, and a new visit evaluates the property again. Keep the existing note URL.

## Authoring and playback

Use the same Markdown file in Obsidian and Glint. Split the note body after frontmatter at top-level standalone `---` lines surrounded by blank lines. Preserve literal delimiters in fenced code and permit a single slide. Reuse the Glint Markdown renderer with the note's original link, asset, and publication context.

Display one content area per slide with the active Glint theme's colors and typography, including light and dark modes. Provide previous and next controls, Left and Right for navigation, Space to advance, and Escape to close. Keep focus in the presentation while it is open and return focus to the start control on close.

## Acceptance checks

- Exercise all four property cases, including a quoted string and a single-slide note.
- Verify the button appears between the note metadata and Markdown body on desktop and mobile.
- Verify automatic start on direct loads and internal navigation, manual start, exit without immediate restart, and restart from the button.
- Compare a shared fixture with Obsidian core Slides for slide boundaries, order, and rendering of headings, text, lists, images, tables, and fenced code.
- Verify the presentation in both light and dark modes and confirm the normal reading page follows the site's publication rules.

See [upstream research](UPSTREAM.md) for the documented behavior and remaining compatibility checks.
