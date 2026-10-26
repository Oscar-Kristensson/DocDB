import { h, hSVG } from '../framework/component';
import * as anm from "../animatedFigures";
import * as db from '../db'
import * as utils from '../utils'
import '../styles/cover.css';
import { type Difficulty } from '../db/struct';
import * as i18n from "../i18n"


/** Resolves once the element has been attached to the document. */
function whenConnected(el: Element): Promise<void> {
    return new Promise((resolve) => {
        const check = () => (el.isConnected ? resolve() : requestAnimationFrame(check));
        check();
    });
}

/** Sizes the svg's viewBox to the text's bounding box so nothing is clipped. */
async function fitViewBoxToText(svg: SVGSVGElement, text: SVGTextElement, pad = 4) {
    await whenConnected(svg);
    await document.fonts.ready; // measure with the real font, not the fallback

    const { x, y, width, height } = text.getBBox();
    svg.setAttribute(
        "viewBox",
        `${x - pad} ${y - pad} ${width + pad * 2} ${height + pad * 2}`
    );
    svg.classList.add("ready"); // start the animation only after fitting
}

function BookInfoContainer(authors: string[], difficulty: Difficulty, lang: i18n.Locale): HTMLElement {
    console.log(lang, difficulty, i18n.t("by"));
    return h("div", { class: "information-container" }, [
        // Authors
        h("div", { class: "authors" }, [
            h("div", { class: "label", style: "animation-delay: 1.1s;" }, [
                utils.capitalizeFirstLetter(i18n.t("by", lang))
            ]),
            h("div", { class: "list" },
                authors.map((author: string,i: number) => h(
                    "div",
                    { class: "author", style: `animation-delay: ${1.2 + (i * 0.1)}s;` },
                    [author]
                ))
            )]

        ),

        // Difficulty
        h("div", { class: "difficulty", style: "animation-delay: 1.6s;" }, [
            utils.capitalizeFirstLetter(i18n.t("difficulty", lang)(difficulty))
        ])
    ])

}



/**
 * @param figureNameOrPath - Either the name of an animatedFigure in its registry or a path to a static image
 */
export function Cover(
    figureNameOrPath: string,
    figureIsAnimated: boolean = true,
    bookIndex: db.DBBookIndex
): HTMLElement {
    // Animated figure / Image
    if (!figureIsAnimated) {
        console.error("Not implemented yet!");
        return h("div", {}, ["Not implemented yet!"]);
    }

    if (figureIsAnimated && !anm.hasFigure(figureNameOrPath)) {
        console.warn(`Could not find the figure with the name ${figureNameOrPath}. Make sure the figure is in the registry`);
        return h("div", {}, [anm.AnimatedFigure("site_failedToLoadImage")]);
    }


    // Title bar
    const textElement = hSVG("text", { x: 0, y: 0 }, [bookIndex.course]) as SVGTextElement;
    const titleElement = hSVG("svg", { class: "title" }, [textElement]) as SVGSVGElement;

    const titleContainer = h("div", { class: "title-container" }, [
        h("div", { class: "pretitle" }, ["Sammanfattning av"]),
        titleElement,
        BookInfoContainer(bookIndex.authors, bookIndex.difficulty, bookIndex.language)

    ])


    fitViewBoxToText(titleElement, textElement);

    return h("div", { class: "cover" }, [
        anm.AnimatedFigure(figureNameOrPath, { class: "cover-animation" }),
        titleContainer,
    ]);
}
