# How to use the search in Turtle

The search field at the top of the sidebar finds Pages by their title, their content and the file names of their Attachments. Press **⌘K** (**Ctrl+K** on Windows and Linux) or **/** to get there, and start typing: results show up while you type.

![Search results in the sidebar](search-results.png)

## Plain words

Type a few words, such as `deploy canary`. Matches in a title come first, and each result shows the passage that matched, with the words highlighted.

- **Typos are forgiven.** `rolback` still finds "Rollback". Short words must be spelt right; longer ones may have a letter or two wrong.
- **Word forms match.** `deploying` finds "deploy" and "deployed", in English and in German.
- **Unfinished words count.** `gloss` already finds "Glossary".

## One Area or every Area

When you look at an Area or one of its Pages, the search covers that Area first. The switch above the results widens it to **Every Area**. Elsewhere, such as on the start screen, it searches every Area.

## Tags

A word written with a leading **#**, such as `#ops`, keeps only the Pages with that Tag. With several, a Page must carry them all. `#ops canary` finds the Pages tagged ops that mention a canary.

## Attachments

A file attached to a Page is found by its name: `pipeline` finds the Page that holds `pipeline.png`, and the result shows the file name.

## Keys

- **↓** and **↑** move through the results, **Enter** opens the marked one.
- **Shift+Enter** opens every result on a page of its own.
- **Escape** empties the field.

You find only what you may read: a Page you have no access to never shows up, not even its title.
