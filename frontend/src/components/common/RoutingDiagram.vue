<template>
  <svg class="diagram" viewBox="0 0 460 228" fill="none" stroke-linejoin="round" aria-hidden="true">
    <defs>
      <pattern id="mesh" width="24" height="14" patternUnits="userSpaceOnUse"><path d="M0 0L24 14M0 14L24 0" stroke="#deded8" stroke-width=".65"/></pattern>
      <pattern id="hatch" width="4" height="4" patternUnits="userSpaceOnUse"><path d="M0 4L4 0" stroke="#8f9289" stroke-width=".7"/></pattern>
      <radialGradient id="edge"><stop offset=".4" stop-color="white"/><stop offset="1"/></radialGradient>
      <mask id="fade"><ellipse cx="230" cy="124" rx="228" ry="111" fill="url(#edge)"/></mask>
      <g id="plate" stroke="#43463f" stroke-width="1.2">
        <path d="M-65 0v12l65 38 65-38V0" fill="#e7e7e2"/>
        <path d="M0 38v12l65-38V0Z" fill="url(#hatch)"/>
        <path d="M0-38 65 0 0 38-65 0Z" fill="#fff"/>
        <path d="m-56 11 4 2m3 2 4 2m3 2 4 2" stroke="#484942" stroke-width="2"/>
      </g>
      <g id="node" stroke="#51534c" stroke-width="1.2">
        <path d="M-15 0v9L0 18 15 9V0Z" fill="#e2e3dc"/><path d="M0 9v9L15 9V0Z" fill="url(#hatch)"/>
        <path d="M-15 0 0-9 15 0 0 9Z" fill="white"/><path d="M-5 0 0-3 5 0 0 3Z" fill="#383a32"/>
      </g>
    </defs>
    <rect width="460" height="228" fill="url(#mesh)" mask="url(#fade)"/>
    <g stroke="#999b92" stroke-dasharray="4 3"><path d="m219 123-78-45H95l-37-22m201 63 79 46h39l32 18M249 92l78-46h49"/><path d="M164 60v75m130-75v75m-64-30v94"/></g>
    <path d="M54 166h55l85-50m86-19 46-27h40l34-20M279 131l34-20h83" stroke="#ed531b" stroke-width="2"/>
    <use href="#node" x="54" y="157"/><use href="#node" x="58" y="47"/><use href="#node" x="400" y="41"/><use href="#node" x="396" y="102"/><use href="#node" x="409" y="174"/>
    <g transform="translate(230 65)">
      <path d="m-70 96 70 41 70-41-70-41z" fill="url(#hatch)" opacity=".55"/>
      <use href="#plate" y="73"/><use href="#plate" y="49"/>
      <g transform="translate(0 26)" stroke="#bc390d"><path d="M-65 0v12l65 38 65-38V0" fill="#f9551a"/><path d="M0 38v12l65-38V0Z" fill="#cb400d"/><path d="M0-38 65 0 0 38-65 0Z" fill="#ff8348"/></g>
      <use href="#plate"/>
      <g transform="matrix(1 .585 -1 .585 0 -18)" fill="#ef531b"><path d="M0 8 8 0h12l-8 8zm0 12L20 0h10L0 30zm15 3 7-7 8 14H19z"/></g>
    </g>
    <g fill="#ef541b"><circle cx="109" cy="166" r="3"/><circle cx="326" cy="70" r="3"/><circle cx="348" cy="111" r="3"/></g>
  </svg>
</template>
