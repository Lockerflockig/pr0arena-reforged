import { createApp } from 'vue'
import { createPinia } from 'pinia'
import './style.css'
import App from './App.vue'
import { preloadAllSounds } from './utils/sounds'

const app = createApp(App)

app.use(createPinia())

// Sounds im Hintergrund vorladen
preloadAllSounds()

app.mount('#app')
