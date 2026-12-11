<script lang="ts">
  import { untrack } from 'svelte'
  import { AREA_COLOR_NAMES, AREA_ICONS, areaColor, areaInitial, markIcon } from '../lib/areaMark'
  import { t, type MessageKey } from '../lib/i18n.svelte'
  import { call, OperationError } from '../lib/ops'
  import type { Area, AreaColor, AreaIcon as IconName } from '../lib/operations.gen'
  import AreaIcon from './AreaIcon.svelte'
  import AreaMark from './AreaMark.svelte'

  /**
   * Where an Admin of an Area chooses, in Area settings, the mark beside its
   * name: an icon or the first letter, and a colour or the one Turtle
   * derives from the Area's ID. Only the palettes are offered, so nothing
   * else can be saved.
   */
  const props: {
    area: Area
    /** The Area as it is once the choice is saved. */
    onchange: (area: Area) => void
  } = $props()
  const areaId = untrack(() => props.area.id)

  /** The choice, empty for the letter or the derived colour. */
  let icon = $state<IconName | ''>(untrack(() => props.area.icon ?? ''))
  let color = $state<AreaColor | ''>(untrack(() => props.area.color ?? ''))
  let saved = $state(untrack(() => `${props.area.icon ?? ''} ${props.area.color ?? ''}`))
  let busy = $state(false)
  let error = $state<string | null>(null)

  const asChosen = $derived({ ...props.area, icon: icon || null, color: color || null })
  /** The colour from the ID, as the first swatch shows it. */
  const fromId = $derived(areaColor(areaId))

  async function submit(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = null
    try {
      const changed = await call('set_area_mark', { area_id: areaId, icon: icon || null, color: color || null })
      saved = `${changed.icon ?? ''} ${changed.color ?? ''}`
      props.onchange(changed)
    } catch (caught) {
      error = caught instanceof OperationError ? caught.message : t('common.something_went_wrong')
    } finally {
      busy = false
    }
  }

  const iconLabel = (name: IconName) => t(`area_mark.icon.${name}` as MessageKey)
  const colorLabel = (name: AreaColor) => t(`area_mark.color.${name}` as MessageKey)
</script>

<form class="stack" onsubmit={submit} aria-labelledby="area-mark-title">
  <h3 class="label" id="area-mark-title">{t('area_mark.heading')}</h3>
  <p class="chosen" aria-hidden="true">
    <AreaMark area={asChosen} large />
    <span>{props.area.name}</span>
  </p>
  <fieldset>
    <legend>{t('area_mark.icon_label')}</legend>
    <div class="icons">
      <label class="choice" title={t('area_mark.letter')}>
        <input type="radio" class="visually-hidden" name="area-icon" value="" bind:group={icon} />
        <span class="tile letter">{areaInitial(props.area.name)}</span>
        <span class="visually-hidden">{t('area_mark.letter')}</span>
      </label>
      {#each AREA_ICONS as name (name)}
        {@const drawing = markIcon({ icon: name })}
        <label class="choice" title={iconLabel(name)}>
          <input type="radio" class="visually-hidden" name="area-icon" value={name} bind:group={icon} />
          <span class="tile">
            {#if drawing}<AreaIcon {drawing} size={16} />{/if}
          </span>
          <span class="visually-hidden">{iconLabel(name)}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <fieldset>
    <legend>{t('area_mark.color_label')}</legend>
    <div class="colors">
      <label class="choice" title={t('area_mark.color_from_id')}>
        <input type="radio" class="visually-hidden" name="area-color" value="" bind:group={color} />
        <span class="tile swatch from-id" style:--fill="var(--color-area-{fromId})" style:--letter="var(--color-area-{fromId}-text)">
          {areaInitial(props.area.name)}
        </span>
        <span class="visually-hidden">{t('area_mark.color_from_id')}</span>
      </label>
      {#each AREA_COLOR_NAMES as name, index (name)}
        <label class="choice" title={colorLabel(name)}>
          <input type="radio" class="visually-hidden" name="area-color" value={name} bind:group={color} />
          <span class="tile swatch" style:--fill="var(--color-area-{index + 1})" style:--letter="var(--color-area-{index + 1}-text)"></span>
          <span class="visually-hidden">{colorLabel(name)}</span>
        </label>
      {/each}
    </div>
  </fieldset>
  <p class="hint">{t('area_mark.hint')}</p>
  <button type="submit" class="btn" disabled={busy || `${icon} ${color}` === saved}>{t('common.save')}</button>
  {#if error}
    <p class="error" role="alert">{error}</p>
  {/if}
</form>

<style>
  form {
    margin-top: var(--space-4);
  }

  .label {
    margin: 0;
    font-size: var(--text-s);
    font-weight: var(--weight-medium);
  }

  .chosen {
    display: flex;
    align-items: center;
    gap: var(--space-2);
    margin: 0;
    font-weight: var(--weight-strong);
  }

  fieldset {
    margin: 0;
    padding: 0;
    border: 0;
    min-width: 0;
  }

  legend {
    padding: 0;
    margin-bottom: var(--space-2);
    font-size: var(--text-s);
    color: var(--color-muted);
  }

  .icons,
  .colors {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-1);
  }

  .choice {
    position: relative;
    display: block;
    cursor: pointer;
  }

  .tile {
    display: grid;
    place-items: center;
    width: var(--size-area-mark-choice);
    height: var(--size-area-mark-choice);
    border: var(--space-hair) solid var(--color-line);
    border-radius: var(--radius-m);
    color: var(--color-text);
  }

  .tile.letter {
    font-weight: var(--weight-strong);
  }

  .swatch {
    background: var(--fill);
    color: var(--letter);
    font-weight: var(--weight-strong);
    font-size: var(--text-s);
  }

  .choice:hover .tile {
    background-color: var(--color-hover);
  }

  .choice:hover .swatch {
    background-color: var(--fill);
    border-color: var(--color-muted);
  }

  .choice input:checked + .tile {
    border-color: var(--color-accent);
    box-shadow: 0 0 0 var(--space-hair) var(--color-accent);
  }

  .choice input:focus-visible + .tile {
    outline: var(--line-thick) solid var(--color-focus);
    outline-offset: var(--space-half);
  }

  .hint,
  .error {
    margin: 0;
  }
</style>
