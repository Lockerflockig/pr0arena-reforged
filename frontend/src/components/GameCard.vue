<script setup lang="ts">
import { computed } from 'vue'
import type { Card } from '../types/game'

const props = defineProps<{
  card: Card
  selected?: boolean
  played?: boolean
  highlightedTrait?: string  // Zeigt den Wert dieses Traits über der Karte an (z.B. für Chaos Counter)
}>()

defineEmits<{
  click: []
}>()

// Wert des hervorgehobenen Traits aus der Karte holen
const highlightedTraitValue = computed(() => {
  if (!props.highlightedTrait || !props.card.combat_values) return null
  const cv = props.card.combat_values.find(v => v.unit === props.highlightedTrait)
  return cv ? cv.value : null
})

// Kartentyp aus dem Kartennamen extrahieren
type CardRarity = 'common' | 'promo' | 'xmas' | 'rainbow' | 'semirare' | 'artworks' | 'special' | 'holo' |
  'special-shiny' | 'special-cosmic' | 'special-gold' | 'special-fire' | 'special-cyan' | 'special-purple'

// Basis-Rarity aus dem Kartennamen ermitteln
const cardRarity = computed<CardRarity>(() => {
  const name = props.card.card_name || ''

  // Special Editions mit individuellen Effekten
  if (name.includes('SirCumalot-Shiny')) return 'special-shiny'
  if (name.includes('pr0game Statistics')) return 'special-cosmic'
  if (name.includes('Nero Promo Rare')) return 'special-gold'
  if (name.includes('RIP Server')) return 'special-fire'
  if (name.includes('Bannhammer')) return 'special-cyan'
  if (name.includes('Cornag Banned')) return 'special-purple'

  // Standard Special Editions (dezenter goldener Glow)
  if (name.includes('saved the day')) return 'special'
  if (name.includes('Combat Report Author')) return 'special'
  if (name.includes('umode_1')) return 'special'
  if (name.includes('Catchup')) return 'special'

  // Xmas-Karten (vor anderen Checks wegen Kombinationen wie "Rare xmas")
  if (/xmas/i.test(name)) return 'xmas'

  // Rainbow-Rare
  if (/rainbow[- ]?rare/i.test(name)) return 'rainbow'

  // Semi-Rare
  if (/semi[- ]?rare/i.test(name)) return 'semirare'

  // Artwork (explizit "Artwork" oder "by <Name>" ohne "signed")
  if (/\bartwork\b/i.test(name) || (/\bby\s+\w+/i.test(name) && !/signed\s+by/i.test(name))) return 'artworks'

  // Promo
  if (/\bpromo\b/i.test(name)) return 'promo'

  // Holo (nur wenn keine andere Rarity)
  if (/\bholo\b/i.test(name)) return 'holo'

  // Common
  if (/\bcommon\b/i.test(name)) return 'common'

  // Fallback
  return 'common'
})

// Signiert-Status (kann mit jeder Rarity kombiniert werden)
const isSigned = computed(() => /signed\s+by/i.test(props.card.card_name || ''))

// Holo-Status (kann mit anderen Rarities kombiniert werden)
const isHolo = computed(() => /\bholo\b/i.test(props.card.card_name || ''))
</script>

<template>
  <div class="card" :class="[cardRarity, { selected, played, signed: isSigned, holo: isHolo }]" @click="$emit('click')">
    <!-- Hervorgehobener Trait-Wert (z.B. für Chaos Counter) -->
    <div v-if="highlightedTraitValue" class="trait-badge">
      <span class="trait-name">{{ highlightedTrait }}</span>
      <span class="trait-value">{{ highlightedTraitValue }}</span>
    </div>
    <img :src="card.image_url" :alt="card.card_name" />
    <!-- Snowflakes für Xmas-Karten -->
    <div v-if="cardRarity === 'xmas'" class="snowflakes">
      <span v-for="i in 6" :key="i" class="snowflake">❄</span>
    </div>
    <!-- Rainbow-Effekt Overlay -->
    <div v-if="cardRarity === 'rainbow'" class="rainbow-overlay"></div>
    <!-- Signatur-Effekt (kann mit jeder Rarity kombiniert werden) -->
    <div v-if="isSigned" class="signed-overlay">
      <span class="signature">✒</span>
    </div>
    <!-- Artwork Shimmer -->
    <div v-if="cardRarity === 'artworks'" class="artwork-shimmer"></div>
    <!-- Holo Shimmer (als Modifier für andere Rarities) -->
    <div v-if="isHolo && cardRarity !== 'holo'" class="holo-shimmer"></div>
    <!-- Special Edition Effekte -->
    <div v-if="cardRarity === 'special'" class="special-sparkles">
      <span v-for="i in 5" :key="i" class="sparkle">✦</span>
    </div>
    <!-- Shiny: Regenbogen-Sterne -->
    <div v-if="cardRarity === 'special-shiny'" class="shiny-stars">
      <span v-for="i in 6" :key="i" class="star">✧</span>
    </div>
    <!-- Cosmic: Kosmische Partikel -->
    <div v-if="cardRarity === 'special-cosmic'" class="cosmic-particles">
      <span v-for="i in 4" :key="i" class="particle">◆</span>
    </div>
  </div>
</template>

<style scoped>
.card {
  width: 175px;
  cursor: pointer;
  transition: transform 0.3s ease, box-shadow 0.3s ease, opacity 0.3s ease, z-index 0s;
  border-radius: 12px;
  overflow: visible;
  position: relative;
  z-index: 1;
}

/* Trait Badge über der Karte */
.trait-badge {
  position: absolute;
  top: -30px;
  left: 50%;
  transform: translateX(-50%);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  background: linear-gradient(135deg, rgba(255, 215, 0, 0.95), rgba(255, 180, 0, 0.95));
  padding: 4px 12px;
  border-radius: 8px;
  border: 2px solid gold;
  box-shadow: 0 0 15px rgba(255, 215, 0, 0.6), 0 4px 8px rgba(0, 0, 0, 0.3);
  z-index: 100;
  animation: traitBadgePulse 1.5s ease-in-out infinite;
}

.trait-badge .trait-name {
  font-size: 0.6rem;
  font-weight: bold;
  color: rgba(0, 0, 0, 0.6);
  text-transform: uppercase;
  letter-spacing: 0.5px;
}

.trait-badge .trait-value {
  font-size: 1.1rem;
  font-weight: bold;
  color: #1a1a2e;
  text-shadow: 0 1px 0 rgba(255, 255, 255, 0.5);
}

@keyframes traitBadgePulse {
  0%, 100% {
    box-shadow: 0 0 15px rgba(255, 215, 0, 0.6), 0 4px 8px rgba(0, 0, 0, 0.3);
  }
  50% {
    box-shadow: 0 0 25px rgba(255, 215, 0, 0.9), 0 4px 12px rgba(0, 0, 0, 0.4);
  }
}

.card:hover:not(.played) {
  transform: translateY(-15px) scale(1.15);
  z-index: 10;
}

.card.selected {
  box-shadow: 0 0 25px rgba(0, 255, 0, 0.8);
  transform: translateY(-20px) scale(1.1);
  z-index: 10;
}

.card.played {
  opacity: 0;
  transform: scale(0.5);
  pointer-events: none;
}

.card img {
  width: 100%;
  display: block;
}

/* ===== PROMO - Rötliches Glühen ===== */
.card.promo {
  box-shadow: 0 0 20px rgba(255, 80, 80, 0.6), 0 0 40px rgba(255, 50, 50, 0.3);
  animation: promoGlow 2s ease-in-out infinite;
}

@keyframes promoGlow {
  0%, 100% {
    box-shadow: 0 0 20px rgba(255, 80, 80, 0.6), 0 0 40px rgba(255, 50, 50, 0.3);
  }
  50% {
    box-shadow: 0 0 30px rgba(255, 100, 100, 0.8), 0 0 60px rgba(255, 50, 50, 0.5);
  }
}

/* ===== XMAS - Grünes Glühen mit Schneeflocken ===== */
.card.xmas {
  box-shadow: 0 0 20px rgba(0, 200, 100, 0.6), 0 0 40px rgba(0, 150, 80, 0.3);
  animation: xmasGlow 2s ease-in-out infinite;
}

@keyframes xmasGlow {
  0%, 100% {
    box-shadow: 0 0 20px rgba(0, 200, 100, 0.6), 0 0 40px rgba(0, 150, 80, 0.3);
  }
  50% {
    box-shadow: 0 0 30px rgba(50, 255, 150, 0.8), 0 0 60px rgba(0, 200, 100, 0.5);
  }
}

.snowflakes {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

.snowflake {
  position: absolute;
  color: white;
  font-size: 14px;
  opacity: 0.8;
  text-shadow: 0 0 5px rgba(255, 255, 255, 0.8);
  animation: snowfall 3s linear infinite;
}

.snowflake:nth-child(1) { left: 10%; animation-delay: 0s; font-size: 12px; }
.snowflake:nth-child(2) { left: 30%; animation-delay: 0.5s; font-size: 16px; }
.snowflake:nth-child(3) { left: 50%; animation-delay: 1s; font-size: 10px; }
.snowflake:nth-child(4) { left: 70%; animation-delay: 1.5s; font-size: 14px; }
.snowflake:nth-child(5) { left: 85%; animation-delay: 2s; font-size: 12px; }
.snowflake:nth-child(6) { left: 20%; animation-delay: 2.5s; font-size: 8px; }

@keyframes snowfall {
  0% {
    top: -20px;
    opacity: 0;
    transform: translateX(0) rotate(0deg);
  }
  10% {
    opacity: 0.8;
  }
  90% {
    opacity: 0.8;
  }
  100% {
    top: 100%;
    opacity: 0;
    transform: translateX(10px) rotate(360deg);
  }
}

/* ===== RAINBOW - Regenbogen-Effekt ===== */
.card.rainbow {
  animation: rainbowBorder 3s linear infinite;
}

@keyframes rainbowBorder {
  0% { box-shadow: 0 0 20px rgba(255, 0, 0, 0.7), 0 0 40px rgba(255, 0, 0, 0.3); }
  16% { box-shadow: 0 0 20px rgba(255, 165, 0, 0.7), 0 0 40px rgba(255, 165, 0, 0.3); }
  33% { box-shadow: 0 0 20px rgba(255, 255, 0, 0.7), 0 0 40px rgba(255, 255, 0, 0.3); }
  50% { box-shadow: 0 0 20px rgba(0, 255, 0, 0.7), 0 0 40px rgba(0, 255, 0, 0.3); }
  66% { box-shadow: 0 0 20px rgba(0, 150, 255, 0.7), 0 0 40px rgba(0, 150, 255, 0.3); }
  83% { box-shadow: 0 0 20px rgba(150, 0, 255, 0.7), 0 0 40px rgba(150, 0, 255, 0.3); }
  100% { box-shadow: 0 0 20px rgba(255, 0, 0, 0.7), 0 0 40px rgba(255, 0, 0, 0.3); }
}

.rainbow-overlay {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    135deg,
    rgba(255, 0, 0, 0.1) 0%,
    rgba(255, 165, 0, 0.1) 16%,
    rgba(255, 255, 0, 0.1) 33%,
    rgba(0, 255, 0, 0.1) 50%,
    rgba(0, 150, 255, 0.1) 66%,
    rgba(150, 0, 255, 0.1) 83%,
    rgba(255, 0, 0, 0.1) 100%
  );
  background-size: 200% 200%;
  animation: rainbowShift 4s linear infinite;
}

@keyframes rainbowShift {
  0% { background-position: 0% 0%; }
  100% { background-position: 200% 200%; }
}

/* ===== SIGNED - Gold/Signatur-Effekt (Modifier) ===== */
/* Signatur-Overlay für alle signierten Karten */
.signed-overlay {
  position: absolute;
  inset: 0;
  pointer-events: none;
  display: flex;
  align-items: flex-end;
  justify-content: flex-end;
  padding: 8px;
}

.signature {
  font-size: 24px;
  color: gold;
  text-shadow: 0 0 10px rgba(255, 215, 0, 0.8), 0 2px 4px rgba(0, 0, 0, 0.5);
  animation: signatureShine 2s ease-in-out infinite;
}

@keyframes signatureShine {
  0%, 100% { opacity: 0.7; transform: scale(1); }
  50% { opacity: 1; transform: scale(1.1); }
}

/* Goldener Rand für signierte Karten (zusätzlich zur Basis-Rarity) */
.card.signed::after {
  content: '';
  position: absolute;
  inset: -2px;
  border: 2px solid gold;
  border-radius: 14px;
  pointer-events: none;
  animation: signedBorder 2s ease-in-out infinite;
}

@keyframes signedBorder {
  0%, 100% { border-color: rgba(255, 215, 0, 0.6); }
  50% { border-color: rgba(255, 215, 0, 1); }
}

/* ===== HOLO - Holografischer Schimmer-Effekt ===== */
.card.holo {
  box-shadow: 0 0 15px rgba(200, 200, 255, 0.5), 0 0 30px rgba(150, 150, 255, 0.3);
  animation: holoGlow 3s ease-in-out infinite;
}

@keyframes holoGlow {
  0%, 100% {
    box-shadow: 0 0 15px rgba(200, 200, 255, 0.5), 0 0 30px rgba(150, 150, 255, 0.3);
  }
  33% {
    box-shadow: 0 0 20px rgba(255, 200, 200, 0.6), 0 0 40px rgba(255, 150, 150, 0.3);
  }
  66% {
    box-shadow: 0 0 20px rgba(200, 255, 200, 0.6), 0 0 40px rgba(150, 255, 150, 0.3);
  }
}

/* Holo-Schimmer Overlay (für Holo als Modifier) */
.holo-shimmer {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    135deg,
    transparent 0%,
    rgba(255, 255, 255, 0.1) 25%,
    rgba(255, 200, 255, 0.2) 50%,
    rgba(200, 255, 255, 0.1) 75%,
    transparent 100%
  );
  background-size: 400% 400%;
  animation: holoShimmer 4s ease-in-out infinite;
}

@keyframes holoShimmer {
  0%, 100% { background-position: 0% 0%; }
  50% { background-position: 100% 100%; }
}

/* ===== SPECIAL EDITION - Funkelnder Effekt ===== */
.card.special {
  box-shadow: 0 0 20px rgba(255, 200, 100, 0.6), 0 0 40px rgba(255, 150, 50, 0.4);
  animation: specialGlow 2s ease-in-out infinite;
}

@keyframes specialGlow {
  0%, 100% {
    box-shadow: 0 0 20px rgba(255, 200, 100, 0.6), 0 0 40px rgba(255, 150, 50, 0.4);
  }
  50% {
    box-shadow: 0 0 30px rgba(255, 220, 150, 0.8), 0 0 60px rgba(255, 180, 80, 0.5);
  }
}

.special-sparkles {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

.sparkle {
  position: absolute;
  color: gold;
  font-size: 12px;
  opacity: 0;
  text-shadow: 0 0 8px rgba(255, 215, 0, 0.9);
  animation: sparkleAnim 2s ease-in-out infinite;
}

.sparkle:nth-child(1) { top: 10%; left: 15%; animation-delay: 0s; }
.sparkle:nth-child(2) { top: 20%; left: 80%; animation-delay: 0.4s; }
.sparkle:nth-child(3) { top: 60%; left: 10%; animation-delay: 0.8s; }
.sparkle:nth-child(4) { top: 75%; left: 75%; animation-delay: 1.2s; }
.sparkle:nth-child(5) { top: 40%; left: 50%; animation-delay: 1.6s; }

@keyframes sparkleAnim {
  0%, 100% { opacity: 0; transform: scale(0.5) rotate(0deg); }
  50% { opacity: 1; transform: scale(1.2) rotate(180deg); }
}

/* ===== SPECIAL-SHINY - SirCumalot Regenbogen-Glitzer ===== */
.card.special-shiny {
  animation: shinyRainbow 3s linear infinite;
}

@keyframes shinyRainbow {
  0% { box-shadow: 0 0 25px rgba(255, 0, 100, 0.7), 0 0 50px rgba(255, 0, 100, 0.4); }
  20% { box-shadow: 0 0 25px rgba(255, 150, 0, 0.7), 0 0 50px rgba(255, 150, 0, 0.4); }
  40% { box-shadow: 0 0 25px rgba(100, 255, 0, 0.7), 0 0 50px rgba(100, 255, 0, 0.4); }
  60% { box-shadow: 0 0 25px rgba(0, 200, 255, 0.7), 0 0 50px rgba(0, 200, 255, 0.4); }
  80% { box-shadow: 0 0 25px rgba(200, 0, 255, 0.7), 0 0 50px rgba(200, 0, 255, 0.4); }
  100% { box-shadow: 0 0 25px rgba(255, 0, 100, 0.7), 0 0 50px rgba(255, 0, 100, 0.4); }
}

.shiny-stars {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

.star {
  position: absolute;
  font-size: 16px;
  opacity: 0;
  animation: starTwinkle 1.5s ease-in-out infinite;
}

.star:nth-child(1) { top: 8%; left: 12%; color: #ff6b6b; animation-delay: 0s; }
.star:nth-child(2) { top: 15%; left: 85%; color: #ffd93d; animation-delay: 0.25s; }
.star:nth-child(3) { top: 45%; left: 8%; color: #6bcb77; animation-delay: 0.5s; }
.star:nth-child(4) { top: 70%; left: 88%; color: #4d96ff; animation-delay: 0.75s; }
.star:nth-child(5) { top: 85%; left: 20%; color: #9b59b6; animation-delay: 1s; }
.star:nth-child(6) { top: 50%; left: 50%; color: #fff; animation-delay: 1.25s; font-size: 20px; }

@keyframes starTwinkle {
  0%, 100% { opacity: 0; transform: scale(0.3) rotate(0deg); }
  50% { opacity: 1; transform: scale(1.3) rotate(180deg); }
}

/* ===== SPECIAL-COSMIC - unnamed_1 pr0game Statistics ===== */
.card.special-cosmic {
  animation: cosmicGlow 4s ease-in-out infinite;
}

@keyframes cosmicGlow {
  0%, 100% {
    box-shadow: 0 0 25px rgba(150, 50, 255, 0.7), 0 0 50px rgba(255, 100, 200, 0.4);
  }
  33% {
    box-shadow: 0 0 30px rgba(100, 150, 255, 0.8), 0 0 60px rgba(150, 50, 255, 0.5);
  }
  66% {
    box-shadow: 0 0 30px rgba(255, 100, 200, 0.8), 0 0 60px rgba(100, 150, 255, 0.5);
  }
}

.cosmic-particles {
  position: absolute;
  inset: 0;
  pointer-events: none;
  overflow: hidden;
}

.particle {
  position: absolute;
  font-size: 10px;
  opacity: 0;
  animation: cosmicFloat 3s ease-in-out infinite;
}

.particle:nth-child(1) { top: 20%; left: 15%; color: #a855f7; animation-delay: 0s; }
.particle:nth-child(2) { top: 30%; left: 80%; color: #ec4899; animation-delay: 0.75s; }
.particle:nth-child(3) { top: 65%; left: 20%; color: #6366f1; animation-delay: 1.5s; }
.particle:nth-child(4) { top: 75%; left: 70%; color: #8b5cf6; animation-delay: 2.25s; }

@keyframes cosmicFloat {
  0%, 100% { opacity: 0; transform: translateY(0) scale(0.5); }
  50% { opacity: 0.9; transform: translateY(-10px) scale(1.2); }
}

/* ===== SPECIAL-GOLD - Nero Promo Rare ===== */
.card.special-gold {
  box-shadow: 0 0 30px rgba(255, 215, 0, 0.8), 0 0 60px rgba(255, 180, 0, 0.5);
  animation: goldShine 2s ease-in-out infinite;
}

@keyframes goldShine {
  0%, 100% {
    box-shadow: 0 0 30px rgba(255, 215, 0, 0.8), 0 0 60px rgba(255, 180, 0, 0.5);
  }
  50% {
    box-shadow: 0 0 45px rgba(255, 230, 100, 1), 0 0 90px rgba(255, 200, 50, 0.7);
  }
}

/* ===== SPECIAL-FIRE - reflexrecon RIP Server ===== */
.card.special-fire {
  animation: fireGlow 1.5s ease-in-out infinite;
}

@keyframes fireGlow {
  0%, 100% {
    box-shadow: 0 0 25px rgba(255, 100, 0, 0.7), 0 0 50px rgba(255, 50, 0, 0.4);
  }
  50% {
    box-shadow: 0 0 35px rgba(255, 150, 50, 0.9), 0 0 70px rgba(255, 80, 0, 0.6);
  }
}

/* ===== SPECIAL-CYAN - Bannhammer-Bob ===== */
.card.special-cyan {
  animation: cyanPulse 2s ease-in-out infinite;
}

@keyframes cyanPulse {
  0%, 100% {
    box-shadow: 0 0 25px rgba(0, 220, 255, 0.7), 0 0 50px rgba(0, 180, 220, 0.4);
  }
  50% {
    box-shadow: 0 0 40px rgba(100, 255, 255, 0.9), 0 0 80px rgba(0, 220, 255, 0.6);
  }
}

/* ===== SPECIAL-PURPLE - Cornag Banned ===== */
.card.special-purple {
  animation: purplePrison 2.5s ease-in-out infinite;
}

@keyframes purplePrison {
  0%, 100% {
    box-shadow: 0 0 25px rgba(150, 50, 200, 0.7), 0 0 50px rgba(100, 0, 150, 0.4);
  }
  50% {
    box-shadow: 0 0 35px rgba(200, 100, 255, 0.9), 0 0 70px rgba(150, 50, 200, 0.6);
  }
}

/* ===== SEMI RARE - Lila Glühen ===== */
.card.semirare {
  box-shadow: 0 0 20px rgba(180, 80, 255, 0.6), 0 0 40px rgba(130, 50, 200, 0.3);
  animation: semirareGlow 2s ease-in-out infinite;
}

@keyframes semirareGlow {
  0%, 100% {
    box-shadow: 0 0 20px rgba(180, 80, 255, 0.6), 0 0 40px rgba(130, 50, 200, 0.3);
  }
  50% {
    box-shadow: 0 0 30px rgba(200, 100, 255, 0.8), 0 0 60px rgba(150, 70, 220, 0.5);
  }
}

/* ===== ARTWORKS - Dezenter Kunst-Effekt ===== */
.card.artworks {
  box-shadow: 0 0 12px rgba(100, 200, 255, 0.3), 0 0 25px rgba(255, 150, 200, 0.15);
  animation: artworkGlow 4s ease-in-out infinite;
}

@keyframes artworkGlow {
  0%, 100% {
    box-shadow: 0 0 12px rgba(100, 200, 255, 0.3), 0 0 25px rgba(255, 150, 200, 0.15);
  }
  50% {
    box-shadow: 0 0 18px rgba(150, 200, 255, 0.4), 0 0 35px rgba(200, 150, 255, 0.2);
  }
}

.artwork-shimmer {
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: linear-gradient(
    110deg,
    transparent 30%,
    rgba(255, 255, 255, 0.15) 45%,
    rgba(255, 255, 255, 0.25) 50%,
    rgba(255, 255, 255, 0.15) 55%,
    transparent 70%
  );
  background-size: 200% 100%;
  animation: shimmer 5s ease-in-out infinite;
}

@keyframes shimmer {
  0% { background-position: 200% 0; }
  100% { background-position: -200% 0; }
}

/* Tablet */
@media (max-width: 768px) {
  .card {
    width: 140px;
  }

  .card:hover:not(.played) {
    transform: translateY(-10px) scale(1.12);
  }

  .card.selected {
    transform: translateY(-15px) scale(1.05);
  }

  .snowflake {
    font-size: 10px;
  }

  .signature {
    font-size: 18px;
    padding: 5px;
  }
}

/* Mobile - Touch-optimiert */
@media (max-width: 480px) {
  .card {
    width: 70px;
    border-radius: 8px;
    /* Touch-Bereich vergrößern */
    padding: 5px;
    margin: -5px;
  }

  /* Trait Badge auf Mobile kompakter */
  .trait-badge {
    top: -22px;
    padding: 2px 8px;
    border-radius: 6px;
    gap: 1px;
  }

  .trait-badge .trait-name {
    font-size: 0.5rem;
  }

  .trait-badge .trait-value {
    font-size: 0.85rem;
  }

  /* Hover deaktivieren auf Touch-Geräten */
  .card:hover:not(.played) {
    transform: none;
    z-index: 1;
  }

  /* Nur bei aktiver Berührung reagieren */
  .card:active:not(.played) {
    transform: translateY(-15px) scale(1.15);
    z-index: 50;
  }

  .card.selected {
    transform: translateY(-20px) scale(1.1);
    box-shadow: 0 0 20px rgba(0, 255, 0, 0.9);
    z-index: 50;
  }

  .snowflake {
    font-size: 8px;
  }

  .signature {
    font-size: 14px;
    padding: 4px;
  }
}
</style>
