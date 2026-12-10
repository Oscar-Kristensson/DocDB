import './style.css';
// import Plotly from 'plotly.js-dist-min';
// import { Counter } from './counter.ts'
import { mount } from './framework/component.ts'
import { App } from './components/App.ts'


document.addEventListener('DOMContentLoaded', () => {
    mount(App, document.querySelector("body")!);

});
