import './style.css';
import 'katex/dist/katex.min.css';
// import { Counter } from './counter.ts'
import { mount } from './framework/component.ts'
import { App } from './components/App.ts'


document.addEventListener('DOMContentLoaded', () => {
    mount(App, document.querySelector("body")!);

});

