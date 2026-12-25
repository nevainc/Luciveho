import { mount } from 'svelte';
import App from './App.svelte';
import './prism.css';

mount(App, { target: document.getElementById('app')! });
