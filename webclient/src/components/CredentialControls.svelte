<script lang="ts">
  interface Props {
    authenticated: boolean;
    onLogin: (username: string, password: string) => void;
    onChangePassword: (currentPassword: string, newPassword: string) => void;
  }

  let { authenticated, onLogin, onChangePassword }: Props = $props();
  let username = $state("");
  let password = $state("");
  let currentPassword = $state("");
  let newPassword = $state("");

  function login(event: SubmitEvent) {
    event.preventDefault();
    onLogin(username, password);
    password = "";
  }

  function changePassword(event: SubmitEvent) {
    event.preventDefault();
    onChangePassword(currentPassword, newPassword);
    currentPassword = "";
    newPassword = "";
  }
</script>

<details>
  <summary>Account</summary>
  {#if !authenticated}
    <form onsubmit={login}>
      <label>
        Username
        <input bind:value={username} autocomplete="username" maxlength="64" required />
      </label>
      <label>
        Password
        <input
          type="password"
          bind:value={password}
          autocomplete="current-password"
          maxlength="1024"
          required
        />
      </label>
      <button type="submit">Log in</button>
    </form>
  {:else}
    <form onsubmit={changePassword}>
      <label>
        Current password
        <input
          type="password"
          bind:value={currentPassword}
          autocomplete="current-password"
          maxlength="1024"
          required
        />
      </label>
      <label>
        New password
        <input
          type="password"
          bind:value={newPassword}
          autocomplete="new-password"
          maxlength="1024"
          required
        />
      </label>
      <button type="submit">Change password</button>
    </form>
  {/if}
</details>

<style>
  details {
    border: 1px solid color-mix(in srgb, currentColor 20%, transparent);
    border-radius: 6px;
    padding: 0.45rem 0.6rem;
  }
  summary {
    cursor: pointer;
    font-size: 0.9rem;
  }
  form {
    display: grid;
    gap: 0.55rem;
    margin-top: 0.65rem;
  }
  label {
    display: grid;
    gap: 0.2rem;
    font-size: 0.8rem;
  }
  input,
  button {
    font: inherit;
    color: inherit;
    padding: 0.45rem 0.55rem;
    border-radius: 6px;
    border: 1px solid color-mix(in srgb, currentColor 30%, transparent);
    background: none;
  }
  button {
    cursor: pointer;
  }
</style>
