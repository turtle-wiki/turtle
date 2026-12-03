<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import AccountForm from '../components/AccountForm.svelte'
  import Field from '../components/Field.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  const { secret }: { secret: string } = $props()

  let password = $state('')

  $effect(() => {
    document.title = t('document.title', { screen: t('password_reset.title') })
  })

  async function reset() {
    session.signedIn(await call('reset_password', { secret, password }))
    router.navigate('/')
  }
</script>

<AccountForm
  heading={t('password_reset.heading')}
  intro={t('password_reset.intro')}
  submitLabel={t('password_reset.submit')}
  onsubmit={reset}
>
  <Field label={t('password_reset.new_password')} type="password" autocomplete="new-password" hint={t('account.password_hint')} bind:value={password} />
</AccountForm>
