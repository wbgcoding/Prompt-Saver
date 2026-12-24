// Finds a chosen microphone or camera again. Windows hands out a new id when a device moves to
// another port or its driver is installed again; the name stays. Same rule as mic_choice.rs.

// "Microphone (2- USB Audio)" is "Microphone (USB Audio)": the number only counts repeats.
export const plainDeviceName = (name) => String(name || "").replace(/(^|\()\d+- /g, "$1").trim().toLowerCase();

// `list` holds { id, name }. The same id wins, then the same name, then the name without number.
export function findDevice(list, id, name) {
  if (!id) return null;
  const byId = list.find((d) => d.id === id);
  if (byId || !name) return byId || null;
  const plain = plainDeviceName(name);
  return list.find((d) => d.name === name) || list.find((d) => plainDeviceName(d.name) === plain) || null;
}
