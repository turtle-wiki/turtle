# How to use the search in Turtle

The search field at the top of the sidebar finds Pages by their title, their content and the file names of their Attachments. Press **⌘K** (**Ctrl+K** on Windows and Linux) or **/** to get there, and start typing: results show up while you type.

![Search results in the sidebar](search-results.png)

## Plain words

Type a few words, such as `deploy canary`. A Page must contain them all. Matches in a title come first, and each result shows the passage that matched, with the words highlighted.

- **Typos are forgiven.** `rolback` still finds "Rollback". Short words must be spelt right; longer ones may have a letter or two wrong.
- **Word forms match.** `deploying` finds "deploy" and "deployed", in English and in German.
- **Unfinished words count.** `gloss` already finds "Glossary".

## One Area or every Area

When you look at an Area or one of its Pages, the search covers that Area first. The switch above the results widens it to **Every Area**. Elsewhere, such as on the start screen, it searches every Area.

## Saying more than plain words

Plain words are all you usually need. When they find too much, a query can say more. Once you click into the search field, a **?** at its end shows it all in short, under **How to search**.

![How to search, behind the ? in the search field](search-syntax.png)

- **`tag:ops`** or **`#ops`** keeps only the Pages with that Tag. With several, a Page must carry them all.
- **`title:rollback`** looks for the word in the title only.
- **`"release a canary"`**, in quotes, finds these words next to each other, as written: no typos, no other word forms.
- **`-`** or **`NOT`** before a word, a Tag or a phrase leaves out the Pages that match it, such as `-#ops` or `NOT draft`.
- **`OR`** between two terms finds the Pages with either of them.
- **`area:Platform`** keeps only the Pages of the Area of that name. Write a name with spaces in quotes: `area:"Team notes"`.
- **`path:Runbooks`** keeps the Pages beneath a Folder or Page of that title, and the Page itself. Titles above it go before it with `/`: `path:"Platform/Runbooks"`.
- **`status:done`** keeps the Pages with that Status in their content.
- **`by:Grace`** or **`by:me`** keeps the Pages whose newest Version holds that person's changes.
- **`updated:>2026-01-01`** and **`created:2025-06`** keep the Pages last changed or created on that day, in that month or year, or before (`<`) or after (`>`) it.
- **`has:attachment`**, **`has:comment`** and **`is:template`** keep the Pages with Attachments, with an open Thread, or that are Templates.
- **`linksto:"Release plan"`** keeps the Pages that link to a Page of that title.

Try these in this Turtle. They find Pages in the Area Platform, so from here in the Handbook switch the search to **Every Area** first:

- `#ops canary` finds "Deploying to production", the Page tagged ops that mentions a canary.
- `title:rollback OR title:glossary` finds "Rollback" and "Glossary", but none of the Pages that only mention them.
- `area:Platform canary -#ops` finds "Glossary": it is in the Area Platform and mentions a canary, but is not tagged ops.

Whatever the search does not understand, such as a quote that is never closed or a field it does not know, it looks for as plain words. A query is never wrong.

## Attachments

A file attached to a Page is found by its name: `pipeline` finds the Page that holds `pipeline.png`, and the result shows the file name.

## Keys

- **↓** and **↑** move through the results, **Enter** opens the marked one.
- **Shift+Enter** opens every result on a page of its own.
- **Escape** empties the field.

You find only what you may read: a Page you have no access to never shows up, not even its title.
