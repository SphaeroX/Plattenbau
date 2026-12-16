<script lang="ts">
  import type { DriveProfile, LibreDriveState, UhdInfo } from "../types";

  let {
    uhd,
    driveProfile = null,
  }: {
    uhd: UhdInfo | null | undefined;
    driveProfile?: DriveProfile | null;
  } = $props();

  const LIBREDRIVE: Record<LibreDriveState, string> = {
    enabled: "Enabled",
    possibleNotEnabled: "Possible, not yet enabled",
    possiblePatchedFirmware: "Possible (mit gepatchter Firmware)",
    unavailable: "Nicht verfügbar",
    unknown: "Unbekannt",
  };

  function yesNoUnknown(value: boolean | null | undefined): string {
    return value === true ? "ja" : value === false ? "nein" : "unbekannt";
  }

  function beeOnOff(value: boolean | null | undefined): string {
    return value === true ? "an" : value === false ? "aus" : "unbekannt";
  }

  let aacsVersion = $derived(driveProfile?.aacsVersion ?? null);
  let aacsVersionText = $derived(aacsVersion !== null ? String(aacsVersion) : "unbekannt");
  let mkbText = $derived(uhd?.mkbVersion != null ? String(uhd.mkbVersion) : "unbekannt");
  let driveBee = $derived(uhd?.busEncryptionEnabled ?? driveProfile?.busEncryptionSupport);
  let driveBeeText = $derived(yesNoUnknown(driveBee));
  let aacs2 = $derived.by(() => {
    if (aacsVersion !== null) return aacsVersion >= 2;
    if (uhd?.mkbVersion != null) return uhd.mkbVersion >= 0x40;
    return null;
  });
  let aacs2Bee = $derived.by(() => {
    const bee = uhd?.busEncryptionEnabled ?? null;
    if (aacs2 === false || bee === false) return false;
    if (aacs2 === true && bee === true) return true;
    return null;
  });
  let libredriveText = $derived(uhd ? (LIBREDRIVE[uhd.libredrive] ?? "Unbekannt") : "Unbekannt");
  let beeText = $derived(beeOnOff(uhd?.busEncryptionEnabled));
  let rdkText = $derived(yesNoUnknown(uhd?.readDataKeyCached));
  let capableText = $derived(yesNoUnknown(uhd?.busEncryptionCapable));
</script>

{#if uhd}
  <dl class="uhd" aria-label="UHD-Status">
    <dt>Laufwerk</dt>
    <dd>
      <span>AACS-Version {aacsVersionText}</span>
      <span>MKB {mkbText}</span>
      <span>BEE {driveBeeText}</span>
      <span>AACS2/BEE-fähig {yesNoUnknown(aacs2Bee)}</span>
    </dd>
    <dt>LibreDrive</dt>
    <dd><span>{libredriveText}</span></dd>
    <dt>Bus Encryption</dt>
    <dd>
      <span>BEE {beeText}</span>
      <span>RDK-Cache {rdkText}</span>
      <span>Laufwerk BEE-fähig {capableText}</span>
    </dd>
  </dl>
{/if}

<style>
  .uhd {
    margin: 0;
    display: grid;
    grid-template-columns: max-content 1fr;
    gap: 6px 14px;
    padding: 12px 14px;
    border-radius: 10px;
    background: var(--s2);
    font-size: 13px;
  }
  dt {
    color: var(--mu);
  }
  dd {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 12px;
  }
</style>
