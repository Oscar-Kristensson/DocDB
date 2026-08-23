import { h, mount } from '../framework/component';

const words = ["Apis", "Bananer", "Många", "Roliga", "Äter"];
function generateTestText() {
    let text = "";
    for (let i = 0; i < Math.floor(Math.random() * 1000); i++) {
        text += words[Math.floor(Math.random() * 5)] + " ";
    } 
    return text;
}
function TestBlock(heading: string, text: string): HTMLElement {
    return h('p', { class: 'section-placeholder' }, [
        h("h3", {}, [heading]), 
        text
    ]);
}



export function Chunk() : HTMLElement {
    const chunkContainer = h("div", { class: "chunk"}, []);

    let savedHeight: number = 0;

    
    

    const options = {
        rootMargin: '400px', // Margin around the root (e.g., '100px' triggers early)
    };


    let unmountFunc: Function | null = null;

    let text = generateTestText();


    const callback = (entries: IntersectionObserverEntry[], _observer: IntersectionObserver) => {
        entries.forEach(entry => {
            const target = entry.target as HTMLElement;
            console.log(target);

            if (entry.isIntersecting) {
                // Mount full component
                if (!unmountFunc) {
                    unmountFunc = mount(() => TestBlock("Block", text), target);
                }
                
                // Clear inline height lock once rendered so it can grow naturally if needed
                // Wait for the browser to render the newly mounted component
                // before removing the hardcoded height.
                requestAnimationFrame(() => {
                    // Sometimes frameworks need a double rAF to guarantee DOM paint
                    requestAnimationFrame(() => {
                        target.style.minHeight = '';
                    });
                });
            } else {
                // Measure before unmounting to prevent scroll jumping
                if (target.offsetHeight > 0) {
                    savedHeight = target.offsetHeight;
                }

                // Lock container height and clean up child DOM node
                if (savedHeight > 0) {
                    target.style.minHeight = `${savedHeight}px`;
                }
                
                if (unmountFunc) {
                    unmountFunc();
                    unmountFunc = null;
                }
            }
        });    
    }

    const io = new IntersectionObserver(callback, options);
 
    io.observe(chunkContainer);


    return chunkContainer;
}