# The design of bigjson

**Rule of the owner: the designed pages and the design system are always up to date.** Whoever changes how the page looks, or what a screen shows, changes the design in the same pull request.

| Folder | What it is |
|---|---|
| [`index.html`](index.html) | Every screen, in both looks. Open it in a browser; it needs no server |
| [`system/`](system/index.html) | The design system: principles, colours, fonts, sizes, and every part with its rules |
| [`screens/`](screens/) | One file for each screen. Those under "Not built yet" are approved and wait to be built |
| [`parts/`](parts/) | What is designed and not built yet, and the working preview of the simple view with the filter popup |
| [`mockup/`](mockup/) | The first approved preview, from before there was a page. It stays as it is |

`?theme=light` at the end of an address shows the light look.

## What decides

| Question | Place |
|---|---|
| How does it look | [`system/`](system/README.md), and with it `web/src/styles/tokens.css` |
| What does it do | [The feature maps](../docs/spec/FORMAT.md) and [the user guide](../docs/guide/files.md) |
| What does it say | The catalogue of texts in `crates/bigjson-text/texts/` |

## How it stays up to date

The screens are taken from the running page, with the demo data and a clock that stands still. The style sheets of the design are made from those of the page. So both are compared, not trusted. In `web/`:

```sh
npm test                # fails when a style sheet or a colour of the design is not that of the page
npm run design          # fails when a screen is not what the page shows (about a minute)
```

After a change on purpose, look at the difference, and write the files again:

```sh
npx vitest run test/design.test.ts -u
npm run design -- -u
```

- **A new screen:** add its name to `screens/screens.json` and the way to it to `web/design/steps.ts`.
- **A new or changed part:** change its preview and its rules in `system/components/`. This is done by hand.
- **Designed before it is built:** the piece goes into `parts/`, and a step puts it into the page. When it is built, the piece goes away and the step does what a user does.
- `npm run design` wants Chromium. `BIGJSON_CHROMIUM=<path to chrome>` names one that is installed.

## The two artifacts

The owner looks at the design on claude.ai: the [design system](https://claude.ai/artifact/PyHhyjR1LNxfrgBbT8yS8q) and [every screen](https://claude.ai/artifact/BkpAq8uHuNcy2LQ3dNJ2pE). Their files are made from this folder, never the other way round:

```sh
cd web && node design/artifacts.ts <folder>
```

It writes the files and sends nothing. A Claude session with access to the artifacts sends them, after the pull request is merged. `DESIGN_SYSTEM_VERSION` takes the version of the design system that is live.

## Fonts

Poppins and Lora are under the SIL Open Font License 1.1. Their files and licences are in `web/src/fonts/`.
