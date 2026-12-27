---
description: The shortest way from a folder of notes to a website, with Obsidian or a terminal.
aliases:
  - start/quick-start
tags:
  - obsidian
  - terminal
---

You want to see your notes as a website first and read the details later. Pick one of the two routes.

## With Obsidian

You need Obsidian 1.13 or later and a GitHub account.

1. In **Settings → Community plugins → Browse**, install and enable **Glint Publish**.
2. Run **Glint Publish: Publish changes** from the command palette.
3. Choose **Sign in with GitHub**, enter the code in your browser and allow access to **All repositories**.
4. Pick an address and a title, choose the note that opens first, then choose **Create site**.
5. Clear the files that should stay private, choose **Review and publish** and confirm.

GitHub builds the site and the status bar shows the progress. When it finishes, your notes are online.

If a step looks different from what you expected, [[Publish from Obsidian]] has a picture of each one.

## With a terminal

Download Glint from [GitHub Releases](https://github.com/artsbymat/glint/releases) and put it on your `PATH`. [[Set Up from the Terminal#1. Install Glint|This table]] shows which archive fits your computer.

Create a project and start the preview:

```sh
mkdir travel-notes
cd travel-notes
glint create --no-interactive --title "Travel Notes"
glint build --serve --watch
```

Open `http://localhost:8080`. You see one welcome page.

Now add a note. Save this as `content/Kyoto.md` while the preview is running:

```markdown title="content/Kyoto.md"
Three days on foot and by train.

- [ ] Book a room near the station
```

Then open `content/index.md` and add a link to it:

```markdown
My first trip: [[Kyoto]]
```

The browser refreshes, and the link opens your new page. So far, only your computer can see the site. [[Deploy Your Site]] puts it online.

Next: [[Write Your First Notes]].
