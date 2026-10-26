const loadScreenContainer: HTMLDivElement = document.querySelector(".load-animation")!;

const messageElement: HTMLDivElement | null = loadScreenContainer.querySelector(".small");
let currentToken = 0;


/**
 *
 * @param token - To close a loading screen the correct token must be provided to prevent the user from closing unintentional loadingscreens
 * @param force - Forces the loading screen to close with the wrong token
 */
export function closeLoadingScreen(token: number | undefined, force: boolean = false): boolean {
    if (token !== currentToken && !force) {
        return false;
    }

    document.body.classList.remove("loading", "loading-screen");
    return true;

}

/**
 *
 * @param message - The text message that is shown on the loadingscreen
 * @returns - The token for the current loading screen
 */
export function startLoadingScreen(message: string): number {
    currentToken++;
    document.body.classList.add("loading");

    if (messageElement !== null)
        messageElement.innerText = message;

    setTimeout(() => {
        if (document.body.classList.contains("loading")) {
            document.body.classList.add("loading-screen");
        }
    }, 400);

    return currentToken;

}


export function isValidToken(token: number): boolean {
    return token === currentToken;
}
