import './style.css';
import './styles/placeholder.css';
// import { Counter } from './counter.ts'
import { mount } from './framework/component.ts'
import { App } from './components/App.ts'


document.addEventListener('DOMContentLoaded', () => {
    mount(App, document.querySelector("body")!);

});

