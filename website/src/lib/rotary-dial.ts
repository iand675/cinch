// Tactile hardware rotary dial controller matching Cinch's console dial vocabulary.
// Supports vertical pointer drag, scroll wheel, double-click reset, and keyboard arrows.

export interface RotaryDialHandle {
  setValue(norm: number, silent?: boolean): void;
  getValue(): number;
}

export function bindRotaryDial(
  el: HTMLElement,
  opts: {
    initial: number;
    defaultValue?: number;
    onChange: (norm: number) => void;
    formatValue?: (norm: number) => string;
  },
): RotaryDialHandle {
  let value = clamp01(opts.initial);
  const resetTo = clamp01(opts.defaultValue ?? opts.initial);
  let dragging = false;
  let startY = 0;
  let startVal = value;

  function clamp01(v: number): number {
    return Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0));
  }

  function paint(): void {
    const deg = -135 + value * 270;
    el.style.setProperty('--dial-angle', `${deg.toFixed(1)}deg`);
    el.setAttribute('aria-valuenow', value.toFixed(3));
    if (opts.formatValue) {
      el.setAttribute('aria-valuetext', opts.formatValue(value));
    }
  }

  function commit(next: number, silent = false): void {
    const clamped = clamp01(next);
    value = clamped;
    paint();
    if (!silent) opts.onChange(value);
  }

  el.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    dragging = true;
    startY = e.clientY;
    startVal = value;
    el.setPointerCapture(e.pointerId);
    el.dataset.dragging = 'true';
    el.focus();
  });

  el.addEventListener('pointermove', (e) => {
    if (!dragging) return;
    const sensitivity = e.shiftKey ? 360 : 150;
    const delta = (startY - e.clientY) / sensitivity;
    commit(startVal + delta);
  });

  const endDrag = (e: PointerEvent) => {
    if (!dragging) return;
    dragging = false;
    delete el.dataset.dragging;
    if (el.hasPointerCapture(e.pointerId)) {
      el.releasePointerCapture(e.pointerId);
    }
  };
  el.addEventListener('pointerup', endDrag);
  el.addEventListener('pointercancel', endDrag);

  el.addEventListener('dblclick', () => commit(resetTo));

  el.addEventListener(
    'wheel',
    (e) => {
      e.preventDefault();
      const step = e.shiftKey ? 0.01 : 0.035;
      commit(value + (e.deltaY < 0 ? step : -step));
    },
    { passive: false },
  );

  el.addEventListener('keydown', (e) => {
    const step = e.shiftKey ? 0.01 : 0.04;
    if (e.key === 'ArrowUp' || e.key === 'ArrowRight') {
      e.preventDefault();
      commit(value + step);
    } else if (e.key === 'ArrowDown' || e.key === 'ArrowLeft') {
      e.preventDefault();
      commit(value - step);
    } else if (e.key === 'Home') {
      e.preventDefault();
      commit(0);
    } else if (e.key === 'End') {
      e.preventDefault();
      commit(1);
    }
  });

  paint();

  return {
    setValue(norm: number, silent = true) {
      commit(norm, silent);
    },
    getValue() {
      return value;
    },
  };
}
