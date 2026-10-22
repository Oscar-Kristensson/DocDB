import { registerFigure } from './runtime.ts';

export function initialize() {
    registerFigure('site_failedToLoadImage', {
        svg:    () => import('./site/failedToLoad/figure.svg?raw').then(m => m.default),
        css:    () => import('./site/failedToLoad/figure.css?inline').then(m => m.default),
        script: () => undefined,
    });
}



