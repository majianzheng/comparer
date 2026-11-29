import { computed, onUnmounted, ref, watch, type Ref } from 'vue'

/**
 * Minimal fixed-row-height virtualiser. Keeps the DOM small for 100k+ line files.
 */
export function useVirtual(rowHeight: number, count: Ref<number>, overscan = 10) {
  const scrollTop = ref(0)
  const viewportH = ref(600)
  let ro: ResizeObserver | undefined
  let el: HTMLElement | null = null

  function bind(target: HTMLElement | null) {
    if (!target) return
    el = target
    viewportH.value = target.clientHeight || 600
    ro?.disconnect()
    ro = new ResizeObserver(() => {
      viewportH.value = target.clientHeight || 600
    })
    ro.observe(target)
  }

  function onScroll(e: Event) {
    const t = e.target as HTMLElement
    scrollTop.value = t.scrollTop
    if (!viewportH.value) viewportH.value = t.clientHeight
  }

  const start = computed(() => Math.max(0, Math.floor(scrollTop.value / rowHeight) - overscan))
  const end = computed(() =>
    Math.min(count.value, Math.ceil((scrollTop.value + viewportH.value) / rowHeight) + overscan)
  )
  const offsetY = computed(() => 0)

  function scrollToIndex(i: number, center = true) {
    if (!el) return
    const target = center ? i * rowHeight - el.clientHeight / 2 + rowHeight / 2 : i * rowHeight
    el.scrollTop = Math.max(0, target)
  }

  function syncScrollTop() {
    if (el) scrollTop.value = el.scrollTop
  }

  onUnmounted(() => ro?.disconnect())

  return { scrollTop, viewportH, start, end, offsetY, onScroll, bind, scrollToIndex, syncScrollTop, el: () => el }
}

export function useCharWidth(fontFamily: string, fontSize: number) {
  const width = ref(7.2)
  let measured = false
  function measure() {
    if (measured) return
    const span = document.createElement('span')
    span.style.cssText = `position:absolute;visibility:hidden;white-space:pre;font-family:${fontFamily};font-size:${fontSize}px`
    span.textContent = '0'.repeat(120)
    document.body.appendChild(span)
    const w = span.getBoundingClientRect().width / 120
    span.remove()
    if (w > 0) {
      width.value = w
      measured = true
    }
  }
  measure()
  return width
}
