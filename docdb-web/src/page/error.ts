import { h } from "../framework";
import '../styles/error.css';


export function showErrorScreen(title: string, msg: string) {
    document.body.classList.remove("loading", "loading-screen");
    document.body.classList.add("error")

    const container = h("div", { class: ["error-screen-container"] }, [
        h("div", { class: ["error-container"] }, [
            h("img", {src: "assets/icons/icon_docdb_vector.svg"}),
            h("div", { class: ["text-container"] }, [
                h("h1", {}, [title]),
                h("p", {}, [msg]),

            ]),
        ])
    ])

    document.body.appendChild(container);


}
