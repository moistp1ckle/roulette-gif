# Documentation site

Five short VitePress pages:

- `/` — what it is, one demo GIF, quickstart
- `/get-started` — download/build and first spin
- `/discord-bot` — Python and Node.js bot walkthrough
- `/cli` — arguments, JSON, exit codes
- `/faq` — common problems

## Run

```bash
cd documentation
npm install
npm run dev
npm run build
npm run preview
```

The built site is in `documentation/.vitepress/dist`.

## GitHub Pages

1. Push the repository to GitHub.
2. **Settings → Pages → Source: GitHub Actions**.
3. Push to `main` or run the **Docs** workflow.

The site URL is:

```text
https://<owner>.github.io/<repo>/
```

The workflow reads `GITHUB_REPOSITORY`, so the base path and links match the real
repository. For a custom domain, add `documentation/public/CNAME`, set
`DOCS_BASE=/` and `DOCS_HOSTNAME=https://your.domain/`, and configure DNS.

Local builds use `YOUR_GITHUB_USERNAME/roulette-gif` placeholders unless
`GITHUB_REPOSITORY` is set. Set these variables to override:

| Variable | Example |
|---|---|
| `DOCS_BASE` | `/roulette-gif/` |
| `DOCS_HOSTNAME` | `https://owner.github.io/roulette-gif/` |
| `DOCS_REPO_URL` | `https://github.com/owner/roulette-gif` |

The demo GIF and icons are generated from a real spin:

```bash
npm run gen-demo
```

Examples live in `documentation/examples/python` and
`documentation/examples/nodejs`; both are single files.
