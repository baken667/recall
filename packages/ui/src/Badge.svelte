<!-- A word or two about the state of something. Never a button. -->
<script lang="ts">
  import type { Snippet } from 'svelte'
  import Icon, { type IconName } from './Icon.svelte'

  interface Props {
    tone?: 'plain' | 'marker' | 'alarm'
    icon?: IconName
    children: Snippet
  }
  let { tone = 'plain', icon, children }: Props = $props()
  const tones = {
    plain: 'bg-ink/7 text-faded',
    marker: 'bg-marker text-ink',
    alarm: 'bg-alarm/12 text-alarm',
  }
</script>

<span class={['inline-flex h-4.5 flex-none items-center gap-1 whitespace-nowrap rounded-md px-1.5 text-xs', tones[tone]]}>
  {#if icon}<Icon name={icon} />{/if}{@render children()}
</span>
