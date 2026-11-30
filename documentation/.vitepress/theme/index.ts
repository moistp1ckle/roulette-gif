import DefaultTheme from 'vitepress/theme'
import type { Theme } from 'vitepress'
import Layout from './Layout.vue'
import RepoLink from './components/RepoLink.vue'
import PageLink from './components/PageLink.vue'
import './style.css'

export default {
  extends: DefaultTheme,
  Layout,
  enhanceApp({ app }) {
    app.component('RepoLink', RepoLink)
    app.component('PageLink', PageLink)
  },
} satisfies Theme
