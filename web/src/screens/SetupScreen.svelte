<script lang="ts">
  import { t } from '../lib/i18n.svelte'
  import AccountForm from '../components/AccountForm.svelte'
  import Field from '../components/Field.svelte'
  import PasswordField from '../components/PasswordField.svelte'
  import { call } from '../lib/ops'
  import { router } from '../lib/router.svelte'
  import { session } from '../lib/session.svelte'

  let name = $state('')
  let email = $state('')
  let password = $state('')

  $effect(() => {
    document.title = t('document.title', { screen: t('setup.title') })
  })

  async function createAccount() {
    session.signedIn(await call('create_first_account', { name, email, password }))
    router.navigate('/')
  }
</script>

<AccountForm
  heading={t('setup.heading')}
  intro={t('setup.intro')}
  submitLabel={t('account.create')}
  onsubmit={createAccount}
>
  <Field label={t('account.name')} autocomplete="name" bind:value={name} />
  <Field label={t('account.email')} type="email" autocomplete="email" bind:value={email} />
  <PasswordField
    label={t('account.password')}
    autocomplete="new-password"
    hint={t('account.password_hint')}
    meter
    bind:value={password}
  />
</AccountForm>
