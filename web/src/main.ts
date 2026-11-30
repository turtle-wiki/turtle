import { mount } from 'svelte'
import App from './App.svelte'
import './styles/tokens.css'
import './styles/base.css'

const target = document.getElementById('app')!
// In a Public Turtle the server writes a Page's content into the page for
// search engines (ADR-0015); the app takes over from it.
target.replaceChildren()
mount(App, { target })
