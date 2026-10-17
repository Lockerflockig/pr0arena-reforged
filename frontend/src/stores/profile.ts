// Profilseite: Statistik vom Server, Datenauskunft, Datenschutz-Dialog.

import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { ServerMsg } from '../protocol'
import { downloadData } from '../utils/dataExport'
import { useSessionStore } from './session'

type ProfileMsg = Extract<ServerMsg, { type: 'profile' }>

export const useProfileStore = defineStore('profile', () => {
  /** `null` = noch nicht geladen */
  const data = ref<ProfileMsg | null>(null)
  /** Gewünschtes Format der angeforderten Datenauskunft */
  const pendingExport = ref<'html' | 'json' | null>(null)
  /** Passwort-Änderung gesendet, Antwort steht aus */
  const busy = ref(false)
  /** Profilbild gesendet, Antwort steht aus */
  const avatarBusy = ref(false)
  /** Datenschutz-Dialog offen */
  const privacyOpen = ref(false)

  function onProfile(msg: ProfileMsg) {
    data.value = msg
  }

  function onMyData(msg: Extract<ServerMsg, { type: 'my_data' }>) {
    const format = pendingExport.value
    pendingExport.value = null
    if (format) downloadData(msg.data, useSessionStore().user?.name ?? 'spieler', format)
  }

  return { data, pendingExport, busy, avatarBusy, privacyOpen, onProfile, onMyData }
})
