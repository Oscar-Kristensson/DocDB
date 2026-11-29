import { registerFigure } from './runtime.ts';

export function initialize() {
    registerFigure('site_failedToLoadImage', {
        svg:    () => import('./site/failedToLoad/figure.svg?raw').then(m => m.default),
        css:    () => import('./site/failedToLoad/figure.css?inline').then(m => m.default),
        script: () => undefined,
    });




    registerFigure('Elkretsanalys_cover', {
        svg:    () => import('./Elkretsanalys/cover/figure.svg?raw').then(m => m.default),
        css:    () => import('./Elkretsanalys/cover/figure.css?inline').then(m => m.default),
        script: () => import('./Elkretsanalys/cover/figure'),
    });

    registerFigure('Envariabelsanalys_cover', {
        svg:    () => import('./Envariabelsanalys/cover/figure.svg?raw').then(m => m.default),
        css:    () => import('./Envariabelsanalys/cover/figure.css?inline').then(m => m.default),
        script: () => import('./Envariabelsanalys/cover/figure'),
    });

    registerFigure('DigitalDesign_cover', {
        svg:    () => import('./DigitalDesign/cover/figure.svg?raw').then(m => m.default),
        css:    () => import('./DigitalDesign/cover/figure.css?inline').then(m => m.default),
        script: () => import('./DigitalDesign/cover/figure'),
    });
}
