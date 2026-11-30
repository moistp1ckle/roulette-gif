import { defineConfig } from 'vitepress'

const owner = process.env.GITHUB_REPOSITORY?.split('/')[0] ?? 'YOUR_GITHUB_USERNAME'
const repo = process.env.GITHUB_REPOSITORY?.split('/')[1] ?? 'roulette-gif'
const base = process.env.DOCS_BASE ?? `/${repo}/`
const siteUrl =
  process.env.DOCS_HOSTNAME ?? `https://${owner.toLowerCase()}.github.io/${repo}/`
const repoUrl =
  process.env.DOCS_REPO_URL ?? `https://github.com/${owner}/${repo}`
const site = siteUrl.endsWith('/') ? siteUrl : `${siteUrl}/`

export default defineConfig({
  title: 'roulette-gif',
  description: 'A small CLI that turns a roulette number into a spinning GIF for your Discord bot.',
  base,
  lang: 'en-US',
  srcExclude: ['examples/**', 'scripts/**', 'README.md', 'node_modules/**', 'dist/**'],
  cleanUrls: true,
  lastUpdated: true,
  ignoreDeadLinks: false,
  sitemap: { hostname: site },
  vite: {
    define: {
      __DOCS_REPO_URL__: JSON.stringify(repoUrl),
    },
  },
  head: [
    ['link', { rel: 'icon', type: 'image/png', href: `${base}media/favicon.png` }],
    ['meta', { name: 'theme-color', content: '#2C0B10' }],
    ['meta', { property: 'og:type', content: 'website' }],
    ['meta', { property: 'og:site_name', content: 'roulette-gif' }],
    ['meta', { property: 'og:image', content: `${site}media/og.png` }],
    ['meta', { property: 'og:image:width', content: '1200' }],
    ['meta', { property: 'og:image:height', content: '630' }],
    ['meta', { name: 'twitter:card', content: 'summary_large_image' }],
    ['meta', { name: 'twitter:image', content: `${site}media/og.png` }],
  ],
  markdown: {
    theme: { light: 'github-light-high-contrast', dark: 'github-dark-high-contrast' },
  },
  themeConfig: {
    logo: '/media/logo.png',
    siteTitle: 'roulette-gif',
    nav: [
      { text: 'Roulette', link: '/' },
      { text: 'Get started', link: '/get-started' },
      { text: 'Discord bot', link: '/discord-bot' },
      { text: 'CLI', link: '/cli' },
      { text: 'FAQ', link: '/faq' },
    ],
    sidebar: [
      { text: 'Roulette', link: '/' },
      { text: 'Get started', link: '/get-started' },
      { text: 'Discord bot', link: '/discord-bot' },
      { text: 'CLI reference', link: '/cli' },
      { text: 'FAQ', link: '/faq' },
    ],
    socialLinks: [{ icon: 'github', link: repoUrl }],
    editLink: {
      pattern: `${repoUrl}/edit/main/documentation/:path`,
      text: 'Edit this page on GitHub',
    },
    lastUpdated: { text: 'Last updated' },
    footer: {
      message:
        `Virtual currency only. ` +
        `<a href="${repoUrl}/blob/main/CONTRIBUTING.md">Contributing</a> · ` +
        `<a href="${repoUrl}/blob/main/CHANGELOG.md">Changelog</a>`,
      copyright: 'Released under the MIT license',
    },
    search: { provider: 'local' },
    outline: { level: [2, 3], label: 'On this page' },
    docFooter: { prev: 'Previous', next: 'Next' },
    darkModeSwitchLabel: 'Appearance',
    returnToTopLabel: 'Back to top',
    sidebarMenuLabel: 'Menu',
    externalLinkIcon: true,
  },
})
