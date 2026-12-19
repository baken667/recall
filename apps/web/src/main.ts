import './app.css'
import { mount } from 'svelte'
import App from './App.svelte'
import { app } from './lib/app.svelte'
import init from './wasm/recall_wasm'

await Promise.all([init(), app.start()])
mount(App, { target: document.getElementById('app')! })
