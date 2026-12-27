// Бесконечные анимации (гирлянда, снег, столбики, персонаж) идут 20 кадров в секунду.
// Сами по себе они рисуются с частотой монитора, и окно без остановки грузит
// процессор и видеокарту, хотя на глаз разницы нет.

const PERIOD = 50;

const running = new Map<Animation, number>();
let timer = 0;
let last = 0;

/** Сдвигает все анимации на прошедшее время. Зовётся и вместе с волной, чтобы кадр был общим. */
export function tickAmbient(): void {
  const now = performance.now();
  // Запас в пару миллисекунд: таймер и волна приходят неровно.
  if (now - last < PERIOD - 5) return;
  last = now;
  if (document.hidden) return;
  for (const [animation, start] of running) {
    const target = (animation.effect as KeyframeEffect | null)?.target;
    if (!target?.isConnected || animation.playState === "idle") running.delete(animation);
    // Спрятанный остров не двигается.
    else if (!target.closest(".is-hidden")) animation.currentTime = now - start;
  }
  if (!running.size) {
    clearInterval(timer);
    timer = 0;
  }
}

export function calmAnimations(): void {
  document.addEventListener("animationstart", (event) => {
    for (const animation of (event.target as Element).getAnimations()) {
      if (running.has(animation) || animation.effect?.getTiming().iterations !== Infinity) continue;
      animation.pause();
      running.set(animation, performance.now() - Number(animation.currentTime ?? 0));
    }
    if (running.size && !timer) timer = window.setInterval(tickAmbient, PERIOD);
  });
}
