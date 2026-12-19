<!-- The first letters of a name. It only repeats the name next to it, so it is silent. -->
<script lang="ts">
  let { name }: { name: string } = $props()
  const letters = $derived(
    name
      .split(/[\s.@_-]+/)
      .filter(Boolean)
      .slice(0, 2)
      .map((word) => [...word][0]!.toUpperCase())
      .join(''),
  )
</script>

<span aria-hidden="true" class="inline-flex size-5.5 flex-none items-center justify-center rounded-md bg-marker text-[0.625rem] font-semibold text-ink">{letters}</span>
