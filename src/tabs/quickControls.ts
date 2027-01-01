/** Keep the panel inside the 760px placement span shared by the Windows and Linux backends. */
export function quickPanelSize(screenWidth: number, screenHeight: number, scale: number) {
  const zoom = Math.max(.5, scale / 100);
  return {
    width: Math.max(1, Math.min(752, Math.floor(screenWidth / zoom) - 24)),
    height: Math.max(1, Math.min(366, Math.floor(screenHeight / zoom) - 32)),
  };
}

export const systemPages = {
  network: "ms-settings:network", networks: "ms-availablenetworks:", bluetooth: "ms-settings:bluetooth",
  airplane: "ms-settings:network-airplanemode", accessibility: "ms-settings:easeofaccess-display",
  energy: "ms-settings:powersleep", captions: "ms-settings:easeofaccess-closedcaptioning",
  night: "ms-settings:nightlight", display: "ms-settings:display", sound: "ms-settings:sound",
  settings: "ms-settings:",
} as const;
export type SystemPage = keyof typeof systemPages;

/** Linux already translates just these three targets to native GNOME/KDE pages. */
export function pageTarget(page: SystemPage, linux: boolean) {
  return linux && page !== "network" && page !== "networks" && page !== "bluetooth" ? null : systemPages[page];
}
