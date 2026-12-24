<script module lang="ts">
  import type { RenderNode } from "../lib/bindings/RenderNode";
  import type { ServerMsg } from "../lib/bindings/ServerMsg";

  export type LogEntry = Pick<Extract<ServerMsg, { t: "event" }>, "text" | "node">;

  // An unfamiliar child needs the fallback for the whole event.
  function supported(node: RenderNode): boolean {
    switch (node?.kind) {
      case "paragraphs":
      case "lines":
      case "inline":
        return Array.isArray(node.value) && node.value.every(supported);
      case "list":
        return Array.isArray(node.value?.items) && node.value.items.every((item) => typeof item === "string")
          && typeof node.value.last_separator === "string";
      case "heading":
      case "mention":
      case "text":
        return typeof node.value === "string";
      default:
        return false;
    }
  }
</script>

<script lang="ts">
  let { lines }: { lines: LogEntry[] } = $props();
</script>

{#snippet render(node: RenderNode)}
  {#if node.kind === "heading"}
    <h3>{node.value}</h3>
  {:else if node.kind === "mention"}
    <span class="mention">{node.value}</span>
  {:else if node.kind === "text"}
    {node.value}
  {:else if node.kind === "list"}
    {@const { items, last_separator } = node.value}
    {#each items as item, i}
      {#if i > 0}{i === items.length - 1 ? last_separator : ", "}{/if}<span class="mention">{item}</span>
    {/each}
  {:else}
    {@const separator = node.kind === "paragraphs" ? "\n\n" : node.kind === "lines" ? "\n" : ""}
    {#each node.value as child, i}
      {#if i > 0}{separator}{/if}{@render render(child)}
    {/each}
  {/if}
{/snippet}

<div class="log" role="log" aria-label="Game output" aria-live="polite" aria-relevant="additions">
  {#each lines as line, i (i)}
    <div class="entry" aria-atomic="true">
      {#if line.node && supported(line.node)}
        {@render render(line.node)}
      {:else}
        {line.text}
      {/if}
    </div>
  {/each}
</div>

<style>
  .log {
    flex: 1;
    overflow-y: auto;
    padding: 0.75rem;
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85rem;
    line-height: 1.5;
  }
  .entry {
    overflow-wrap: anywhere;
    white-space: pre-wrap;
  }
  h3 {
    display: inline;
    margin: 0;
    font-size: 1.1em;
  }
  .mention {
    font-weight: 600;
  }
</style>
