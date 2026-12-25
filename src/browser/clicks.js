// Runs on the recorded page, apart from the page's own scripts, which can't see it. It only
// listens. kine puts the name of its own function in the place of REPORT.
if (window === window.top) {
  const now = () => Date.now() / 1000
  const always = { capture: true, passive: true }
  let press
  let moved = 0

  addEventListener('mousemove', e => {
    // As often as a page is drawn, at most.
    if (!e.isTrusted || now() < moved + 0.01) return
    moved = now()
    REPORT(JSON.stringify({ move: moved }))
  }, always)

  addEventListener('mousedown', e => {
    if (!e.isTrusted) return
    const { target, clientX, clientY, button } = e
    const down = now()
    REPORT(JSON.stringify({ click: [down, clientX, clientY, button] }))

    // A pressed look can be seen only if a frame is drawn before the release.
    const current = { down, drawn: false, undone: null, watcher: null }
    press = current
    requestAnimationFrame(() => (current.drawn = true))

    // The page itself may also change this element and change it back. That is a flicker.
    const first = new Map()
    const around = node => node.contains(target) || target.contains(node)
    const note = (node, what, both) => {
      const seen = first.get(node) ?? first.set(node, new Map()).get(node)
      const at = seen.get(what)
      if (at === undefined) seen.set(what, now())
      if (at !== undefined || both) current.undone ??= at ?? now()
    }
    current.watcher = new MutationObserver(changes => {
      for (const { type, target: node, attributeName, addedNodes, removedNodes } of changes) {
        if (type === 'attributes') {
          if (around(node)) note(node, attributeName)
        } else if (around(node) || first.has(node) || [...removedNodes].some(around)) {
          note(node, 'children', addedNodes.length > 0 && removedNodes.length > 0)
        }
      }
    })
    current.watcher.observe(document, { subtree: true, attributes: true, childList: true })
  }, always)

  addEventListener('mouseup', e => {
    if (!e.isTrusted || !press) return
    const current = press
    press = undefined
    // Nobody saw it pressed.
    if (!current.drawn) return current.watcher.disconnect()
    // A busy browser may show the pressed look long after the release, but no later than it draws
    // the second frame after it.
    requestAnimationFrame(() => requestAnimationFrame(() => {
      const shown = now()
      // Longer than a flicker, so that all of it is known.
      setTimeout(() => {
        current.watcher.disconnect()
        REPORT(JSON.stringify({ press: [current.down, shown, current.undone] }))
      }, 200)
    }))
  }, always)
}
