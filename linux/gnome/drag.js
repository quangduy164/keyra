// Each Caps hold gets a fresh object. A cancelled probe can never start a
// drag on a new hold. Coordinates are logical desktop pixels, not screen-local.
export class Selection {
    constructor(origin, pointer, threshold) {
        this.threshold = threshold;
        this.origin = origin;
        this.pointer = pointer;
        this.ready = false;
        this.held = false;
        this.done = false;
    }

    moved([x, y]) {
        return Math.max(Math.abs(x - this.origin[0]), Math.abs(y - this.origin[1])) >= this.threshold;
    }

    update(position) {
        if (!this.done && this.ready && !this.held && this.moved(position)) {
            this.pointer.move(...this.origin);
            this.pointer.press();
            this.held = true;
            this.pointer.move(...position);
        }
        return this.held;
    }

    finish(position = null) {
        this.done = true;
        if (!this.held)
            return false;
        this.held = false;
        this.pointer.release();
        return position !== null && this.moved(position);
    }
}
