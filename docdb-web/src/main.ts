import './style.css'
// import { Counter } from './counter.ts'
import { mount } from './framework/component.ts'
import { App } from './components/App.ts'
import * as db from './db'


document.addEventListener('DOMContentLoaded', () => {
    mount(App, document.querySelector("body")!);


    db.loadManifest()
    .then(response => {
        console.log("Test", response);
        if (response.books.length === 0) throw new Error("There must be at least a single book");
    })
    .catch(e => console.error(e));

});

