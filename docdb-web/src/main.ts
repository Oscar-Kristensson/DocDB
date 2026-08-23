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

        return db.loadBookIndex(response.books[0].name);
    })
    .then(bookIndex => {
        console.log(bookIndex);
        bookIndex.chunks.forEach(async chunk => {
            const data = await db.loadChunk(bookIndex.name, chunk)
            console.log(data);

        })
        
    })
    .catch(e => console.error(e));

});

