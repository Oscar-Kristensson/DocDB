const titleElement: HTMLTitleElement | null = document.querySelector("title");

export function setTitle(title: string) {
    if (titleElement === null) return;
    titleElement.innerText = title;
}
