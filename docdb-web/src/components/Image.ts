import * as db from "../db"
import { BASE_DB } from "../db/struct"
import { h } from "../framework"
import { PlaceholderFigure } from "./Placeholders" // adjust to wherever it lives
import '../styles/image.css';
import * as anm from "../animatedFigures";
import * as i18n from "../i18n"



export function Image(block: db.ImageBlockT): HTMLElement {
    // `height` is nullable now; normalise null -> undefined for the placeholder
    const height = block.height ?? undefined;

    console.log(`${BASE_DB}${block.src}`);

    const img = h("img", {
        src: `${BASE_DB}${block.src}`,
        alt: block.caption ?? "",
        decoding: "async",
    }) as HTMLImageElement;

    img.style.maxWidth = "100%";
    if (height) {
        img.style.height = `${height}px`;
        img.style.objectFit = "contain"; // avoid distortion if max-width kicks in
    } else {
        img.style.height = "auto";
    }

    const caption = block.caption
        ? h("figcaption", {}, [block.caption])
        : null;

    // `id` is what `ref.resolved` points at, so set it only when present
    const attrs: Record<string, string> = {};
    if (block.id) attrs.id = block.id;

    // Start with the placeholder; the img loads off-DOM and is swapped in when ready
    const figure = h("figure", attrs, [PlaceholderFigure(height, !!block.caption)]);

    const show = () => {
        figure.replaceChildren(...(caption ? [img, caption] : [img]));
    };

    const fail = () => {
        const err = h("div", { class: "image-error" }, [
            h("div", { class: "images"}, [
                h("img", { class: "icon", src: `assets/icons/icon_docdb_vector.svg` }, []),
                anm.AnimatedFigure("site_failedToLoadImage")
            ]),
            h("span", { class: "message" }, [i18n.t("failedToLoadImage")]),
        ]);
        if (height) err.style.minHeight = `${height}px`;
        figure.classList.add("error");
        figure.replaceChildren(err);

    };

    img.addEventListener("load", show, { once: true });
    img.addEventListener("error", fail, { once: true });

    // Handles the case where the image was already cached and loaded synchronously
    if (img.complete && img.naturalWidth > 0) show();

    return figure;
}
