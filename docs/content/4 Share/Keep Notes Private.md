---
description: Decide who can open a note with drafts, unlisted pages and passwords.
aliases:
  - features/privacy-and-sharing
  - features/protected-page-demo
tags:
  - privacy
---

Not everything in the trip vault is for everyone. One plan is half finished. One trip is a surprise, and only your family should get the link. The journal is for two people.

![[Who Can Open a Note.excalidraw|static]]

> [!warning] The website and the repository are two different places
> These settings protect the website. If your GitHub repository is public, people can read every file in it, including drafts and the passwords written in them. For private notes, use a private repository or leave the file out of it.

## The plan is not finished

```yaml
---
draft: true
---
```

Glint skips the note. Remove the line when you are ready.

To keep a whole folder out, add its name to the list in your settings:

```yaml title="glint.config.yaml"
configuration:
  ignorePatterns:
    - private
    - templates
    - .obsidian
```

## Only people with the link

```yaml
---
unlisted: true
---
```

Try it: [[Unlisted Trip]] is a page on this site. Search for it, and you will not find it. The link still works for anyone who has it, so do not use this for secrets.

## Only people with the password

```yaml
---
password: kyoto-demo
---
```

Glint encrypts the note during the build. The reader types the password, and the browser opens the text. Open the [[Locked Journal]] and enter `kyoto-demo`.

Choose a long password that you do not use anywhere else. The file name stays visible in search and Explorer. Add `stealth: true` below the password to hide that too.

## Publish only what you approve

If most of your vault is private, turn the rule around:

```yaml title="glint.config.yaml"
plugins:
  explicit-publish: true
```

Now a note goes online only with `publish: true` at the top. With Glint Publish you do not need this, because you tick files yourself. There, `publish: false` or an excluded folder keeps a note out of the list for good.

## Check before you share

Build the site and look in the `public/` folder. If a page is not in there, it is not on your website.

A link in a public note can lead readers to a page that you meant to share with a few people. Ask Glint to list those links:

```sh
glint build --check-links
```

```text
Warning: 2 links from public notes to private notes.
  welcome -> unlisted-trip (unlisted)
  welcome -> locked-journal (password)
```

The build still finishes, because you may want such a link. Remove the ones you did not intend.

You now have everything the trip vault uses. Go back to the homepage to pick a step again.
