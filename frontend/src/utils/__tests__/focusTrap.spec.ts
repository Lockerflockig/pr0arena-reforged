import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { defineComponent, h, nextTick, ref, withDirectives } from 'vue'
import { mount, type VueWrapper } from '@vue/test-utils'
import { vFocusTrap } from '../focusTrap'

// requestAnimationFrame sofort ausführen, damit der Anfangsfokus gleich gesetzt ist
beforeEach(() => vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => (cb(0), 0)))
afterEach(() => vi.unstubAllGlobals())

const Dialog = defineComponent({
  props: { autofocusLast: Boolean },
  setup(props) {
    return () =>
      withDirectives(h('div', { role: 'dialog', id: 'dlg' }, [
        h('button', { id: 'a' }, 'A'),
        h('button', { id: 'b', disabled: true }, 'B (aus)'),
        h('button', { id: 'c', autofocus: props.autofocusLast || undefined }, 'C'),
      ]), [[vFocusTrap]])
  },
})

const Page = defineComponent({
  props: { autofocusLast: Boolean },
  setup(props, { expose }) {
    const open = ref(false)
    expose({ open })
    return () =>
      h('div', [
        h('button', { id: 'opener', onClick: () => (open.value = true) }, 'öffnen'),
        open.value ? h(Dialog, { autofocusLast: props.autofocusLast }) : null,
      ])
  },
})

function tab(shift = false) {
  const e = new KeyboardEvent('keydown', { key: 'Tab', shiftKey: shift, bubbles: true, cancelable: true })
  document.activeElement?.dispatchEvent(e)
  return e
}

let wrapper: VueWrapper | null = null
afterEach(() => {
  wrapper?.unmount()
  wrapper = null
})

async function openDialog(autofocusLast = false) {
  wrapper = mount(Page, { props: { autofocusLast }, attachTo: document.body })
  const opener = document.getElementById('opener')!
  opener.focus()
  ;(wrapper.vm as unknown as { open: boolean }).open = true
  await nextTick()
  return opener
}

describe('v-focus-trap', () => {
  it('springt in den Dialog und hält Tab darin (deaktivierte Buttons übersprungen)', async () => {
    await openDialog()
    expect(document.activeElement?.id).toBe('a')

    // vom letzten weiter → zum ersten; vom ersten zurück → zum letzten
    document.getElementById('c')!.focus()
    expect(tab().defaultPrevented).toBe(true)
    expect(document.activeElement?.id).toBe('a')
    expect(tab(true).defaultPrevented).toBe(true)
    expect(document.activeElement?.id).toBe('c')
  })

  it('nimmt das Element mit autofocus', async () => {
    await openDialog(true)
    expect(document.activeElement?.id).toBe('c')
  })

  it('gibt den Fokus beim Schließen zurück', async () => {
    const opener = await openDialog()
    expect(document.activeElement).not.toBe(opener)
    ;(wrapper!.vm as unknown as { open: boolean }).open = false
    await nextTick()
    expect(document.activeElement).toBe(opener)
  })

  it('holt den Fokus zurück, wenn er außerhalb gelandet ist', async () => {
    await openDialog()
    document.getElementById('opener')!.focus()
    tab()
    expect(document.activeElement?.id).toBe('a')
  })
})
