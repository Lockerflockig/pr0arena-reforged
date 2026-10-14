// Eigene Bestätigungsdialoge statt window.confirm (das zeigt „Abbrechen / OK“ im Stil des Browsers).
//   if (await askConfirm(t('editor.discardChanges'), { ok: t('editor.discard'), danger: true })) …
import { ref } from 'vue'

export interface ConfirmRequest {
  text: string
  ok: string
  cancel?: string
  /** Bestätigen ist eine zerstörerische Aktion (roter Button) */
  danger?: boolean
  resolve: (ok: boolean) => void
}

/** Gerade offener Dialog (angezeigt von ConfirmDialog.vue in App.vue) */
export const pendingConfirm = ref<ConfirmRequest | null>(null)

export function askConfirm(text: string, opts: { ok: string; cancel?: string; danger?: boolean }): Promise<boolean> {
  // ein evtl. noch offener Dialog gilt als abgebrochen
  pendingConfirm.value?.resolve(false)
  return new Promise((resolve) => {
    pendingConfirm.value = {
      text,
      ...opts,
      resolve: (ok) => {
        pendingConfirm.value = null
        resolve(ok)
      },
    }
  })
}
