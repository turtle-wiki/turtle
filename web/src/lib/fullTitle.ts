/**
 * Attached to a title that ends in an ellipsis when it has too little room:
 * pointed at while cut off, it shows whole as a tooltip. A title that fits
 * gets none, so a screen reader does not hear it twice.
 */
export function fullTitleWhenCut(element: HTMLElement): () => void {
  // Measured when pointed at, since the room changes with the sidebar's width.
  const update = () => {
    if (element.scrollWidth > element.clientWidth) element.setAttribute('title', element.textContent ?? '')
    else element.removeAttribute('title')
  }
  element.addEventListener('pointerenter', update)
  return () => element.removeEventListener('pointerenter', update)
}
