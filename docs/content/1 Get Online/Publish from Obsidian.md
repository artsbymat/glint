---
description: Install Glint Publish, connect GitHub and put your first notes online without leaving Obsidian.
tags:
  - obsidian
---

Your trip notes are in Obsidian. A friend asks for the Kyoto list. By the end of this page you can send them a link.

You need Obsidian 1.13 or later and a GitHub account. On a free GitHub plan the repository has to be public, so anyone can also read the files you publish there.

Each picture below is one slide of [[Publish from Obsidian Steps.excalidraw|the full drawing]]. Open it and choose **Present** to go through the steps full screen.

## 1. Install the plugin

Open **Settings → Community plugins → Browse** and search for **Glint Publish**.

![[Publish from Obsidian Steps.excalidraw#^frame=1 Install the plugin]]

## 2. Sign in with GitHub

Open the command palette and run **Glint Publish: Publish changes**. The first time, it opens the **Create your site** window.

![[Publish from Obsidian Steps.excalidraw#^frame=2 Sign in with GitHub]]

## 3. Approve on GitHub

Your browser opens GitHub. Enter only the code that your own Obsidian window shows.

![[Publish from Obsidian Steps.excalidraw#^frame=3 Approve on GitHub|static]]

## 4. Allow access to repositories

Signing in tells GitHub who you are. The plugin also needs permission to save files, so you install it on your account.

![[Publish from Obsidian Steps.excalidraw#^frame=4 Allow access|static]]

> [!note] If you prefer "Only select repositories"
> The new site repository does not exist yet, so you cannot select it now. Add it to the installation on GitHub after the plugin creates it.

## 5. Describe your site

![[Publish from Obsidian Steps.excalidraw#^frame=5 Describe your site]]

The address `<your-name>.github.io` works once per account. If you already use it, choose the second option and add a name, as in `<your-name>.github.io/travel`.

The trip vault opens with `Welcome.md`. The plugin adds `permalink: /index` to that note, which makes it the homepage. If your vault has an `index.md` at the top level, the plugin uses that note.

**Create site** makes the repository and saves the site settings in it. Keep the window open until it finishes.

![[glint-publish-creating-site.webp|500]]

## 6. Choose what goes online

Nothing from your vault is public yet. The next window lists the homepage and every file it leads to, already ticked.

![[Publish from Obsidian Steps.excalidraw#^frame=6 Choose files]]

Read this list slowly the first time. In the trip vault, the homepage links to `Locked Journal.md`, so the journal is ticked too. Clear it if you do not want it in the repository. [[Keep Notes Private]] explains why a password alone does not protect a file in a public repository.

## 7. Wait for the build

![[Publish from Obsidian Steps.excalidraw#^frame=7 Wait for the build]]

When the last step finishes, open your address and send your friend the link.

If the build fails, choose **View on GitHub** to see which step stopped.

## The next day

You add a restaurant to `Street Food.md`. Run **Publish changes** again. The changed note is already ticked, so choose **Review and publish** and confirm.

To take a page down, open its menu in the same window, choose **Remove from site** and confirm in the review. The note stays in your vault.

## See it before you publish

On a desktop computer, run **Preview site** from the command palette. The first time, the plugin asks to download Glint, about 15 MB. The preview opens in your browser and only your computer can see it. It includes notes you have not published yet.

## Change how it looks

Open **Settings → Glint Publish**.

- **Site features** turns search, the graph, Canvas, Excalidraw and other parts on or off.
- **Appearance** creates `glint.css` in your vault for colors and fonts. [[Change the Theme#From Obsidian|Change the Theme]] shows an example.

For everything else, clone the repository and edit it as in [[Configure Your Site]].

Next: [[Write Your First Notes]].
