(() => {
  const playing = [...document.querySelectorAll("video,audio")].some((m) => !m.paused && !m.ended);
  const typed = [...document.querySelectorAll("input,textarea")].some(
    (i) => !["hidden", "checkbox", "radio", "button", "submit"].includes(i.type) && i.value !== i.defaultValue);
  const editing = document.activeElement && document.activeElement.isContentEditable;
  return playing || typed || editing ? "busy" : "idle";
})()
