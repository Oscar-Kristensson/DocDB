import { h, hSVG } from '../framework/component';
import * as anm from "../animatedFigures";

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

/**
 * @param figureNameOrPath - Either the name of an animatedFigure in its registry or a path to a static image
 */
export function Cover(
    figureNameOrPath: string,
    figureIsAnimated: boolean = true,
    title: string
): HTMLElement {
    if (!figureIsAnimated) {
        console.error("Not implemented yet!");
    }

    if (figureIsAnimated && !anm.hasFigure(figureNameOrPath)) {
        console.warn(`Could not find the figure with the name ${figureNameOrPath}. Make sure the figure is in the registry`);
        return h("div", {}, [anm.AnimatedFigure("site_failedToLoadImage")]);
    }

    const textElement = hSVG("text", { x: 0, y: 0 }, [title]) as SVGTextElement;
    const titleElement = hSVG("svg", { class: "title" }, [textElement]) as SVGSVGElement;

    fitViewBoxToText(titleElement, textElement);

    return h("div", { class: "cover" }, [
        anm.AnimatedFigure(figureNameOrPath, { class: "cover-animation" }),
        titleElement,
    ]);
}
