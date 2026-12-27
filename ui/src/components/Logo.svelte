<script lang="ts">
  // A snap fastener: the ring closes around the moment in its middle, in the shape of an S.
  let { size = 24, closing = false }: { size?: number; /** Snaps shut once. */ closing?: boolean } = $props();
</script>

<svg width={size} height={size} viewBox="0 0 32 32" aria-hidden="true" class={{ closing }}>
  <path class="over" d="M23.500 5H16A11 11 0 0 0 5 16v3.500" />
  <path class="under" d="M8.500 27H16a11 11 0 0 0 11-11v-3.500" />
  <circle cx="16" cy="16" r="4.900" />
</svg>

<style>
  svg {
    display: block;
    flex: none;
    fill: none;
    stroke: currentColor;
    stroke-width: 4.6;
  }
  circle {
    fill: var(--accent);
    stroke: none;
  }
  .closing path,
  .closing circle {
    transform-origin: 16px 16px;
    animation: over 0.6s var(--ease);
  }
  .closing .under {
    animation-name: under;
  }
  .closing circle {
    animation-name: caught;
  }
  @keyframes over {
    from {
      transform: translate(-3px, -3px) rotate(-50deg);
      opacity: 0;
    }
  }
  @keyframes under {
    from {
      transform: translate(3px, 3px) rotate(-50deg);
      opacity: 0;
    }
  }
  @keyframes caught {
    0%,
    45% {
      transform: scale(0);
    }
    75% {
      transform: scale(1.25);
    }
  }
</style>
