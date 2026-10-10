import { createApp } from 'vue'
import { createPinia } from 'pinia'
import '@fontsource-variable/space-grotesk'
import './style.css'
import App from './App.vue'
import { installAudioUnlock, preloadSfx } from './utils/audio'

const app = createApp(App)
app.use(createPinia())

preloadSfx()
installAudioUnlock()

app.mount('#app')
