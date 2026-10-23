<script setup lang="ts">
// Booster-Packs im Shop: kaufen und öffnen (eins oder mehrere). Das Öffnen zeigt BoosterOpening.
import { onMounted, ref } from 'vue'
import type { PackView } from '../protocol'
import { send } from '../services/connection'
import { useBoosterStore } from '../stores/boosters'
import { useCardBackStore } from '../stores/cardbacks'
import { askConfirm } from '../utils/confirm'
import { t, tp } from '../i18n'
import { packImage, setLabel as setName } from '../sets'

const store = useBoosterStore()
const cardBacks = useCardBackStore()

onMounted(() => send({ type: 'get_boosters' }))

/** Anzahl je Pack (Kaufen und Öffnen) */
const qty = ref<Record<string, number>>({})
const count = (p: PackView) => Math.max(1, Math.min(100, Math.floor(qty.value[p.id] ?? 1)))
const setLabel = (p: PackView) => (p.sets.length ? p.sets.map(setName).join(', ') : t('boosters.allSets'))

async function buy(p: PackView) {
  const n = count(p)
  if (store.busy) return
  if (!(await askConfirm(t('boosters.buyConfirm', { count: n, name: p.name, price: n * p.price }), { ok: t('boosters.buy') }))) return
  if (send({ type: 'buy_boosters', id: p.id, count: n })) store.busy = true
}

function open(p: PackView, n: number) {
  if (store.busy || n < 1) return
  if (send({ type: 'open_boosters', id: p.id, count: n })) store.busy = true
}
</script>

<template>
  <p v-if="store.packs === null" class="muted">{{ t('common.loading') }}</p>
  <p v-else-if="!store.packs.length" class="muted">{{ t('common.empty') }}</p>
  <ul v-else class="packs" role="tabpanel">
    <li v-for="p in store.packs" :key="p.id" class="pack">
      <div class="art" :class="{ drawn: !packImage(p.image, p.sets) }">
        <img v-if="packImage(p.image, p.sets)" :src="packImage(p.image, p.sets)" alt="" loading="lazy" />
        <span v-else class="art-name">{{ p.name }}</span>
        <span v-if="p.owned" class="owned" :title="t('boosters.owned')">×{{ p.owned }}</span>
      </div>
      <div class="name">{{ p.name }}</div>
      <div class="muted small">{{ tp('boosters.cards', p.cards) }} · {{ setLabel(p) }}</div>
      <label class="qty small">
        {{ t('boosters.count') }}
        <input v-model.number="qty[p.id]" type="number" min="1" max="100" :placeholder="'1'" />
      </label>
      <button class="primary" :disabled="store.busy || cardBacks.coins < count(p) * p.price" @click="buy(p)">
        {{ t('boosters.buy') }} · 🌑 {{ count(p) * p.price }}
      </button>
      <div v-if="p.owned" class="open">
        <button class="ghost" :disabled="store.busy" @click="open(p, 1)">{{ t('boosters.openOne') }}</button>
        <button v-if="p.owned > 1" class="ghost" :disabled="store.busy" @click="open(p, Math.min(count(p) > 1 ? count(p) : p.owned, p.owned))">
          {{ t('boosters.openMany', { n: Math.min(count(p) > 1 ? count(p) : p.owned, p.owned) }) }}
        </button>
      </div>
    </li>
  </ul>
  <p class="muted small">{{ t('boosters.hint') }}</p>
</template>

<style scoped>
.packs {
  list-style: none;
  padding: 0;
  margin: 0;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
  gap: 16px;
}
.pack {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.art {
  position: relative;
  aspect-ratio: 2 / 3;
  border-radius: 8px;
  overflow: hidden;
  display: grid;
  place-items: center;
}
.art img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
/* ohne Bild: gezeichnetes Pack mit Folienglanz */
.art.drawn {
  background:
    linear-gradient(115deg, transparent 30%, rgba(255, 255, 255, 0.18) 45%, transparent 60%),
    linear-gradient(160deg, #1b2a4a, #3a1f5c 55%, #0d1a33);
  border: 1px solid var(--line-strong);
}
.art-name {
  padding: 10px;
  text-align: center;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  font-size: 0.85rem;
}
.owned {
  position: absolute;
  top: 6px;
  right: 6px;
  background: var(--accent);
  color: var(--accent-ink);
  font-weight: 700;
  font-size: 0.8rem;
  padding: 1px 7px;
}
.name {
  font-weight: 600;
  font-size: 0.9rem;
}
.qty {
  display: flex;
  align-items: center;
  gap: 6px;
}
.qty input {
  width: 64px;
}
.open {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.pack button {
  font-size: 0.85rem;
  padding: 4px 8px;
}
</style>
