import { fireEvent, render, screen } from "@testing-library/svelte";
import { describe, expect, it, vi } from "vitest";

import ManualMedia from "../../src/lib/components/ManualMedia.svelte";

describe("ManualMedia", () => {
  it("übernimmt Serientitel und Jahr ohne Suche", async () => {
    const onApply = vi.fn();
    render(ManualMedia, { initialTitle: "DOCTOR_WHO", initialKind: "series", onApply });
    const name = screen.getByLabelText("Titel") as HTMLInputElement;
    expect(name.value).toBe("DOCTOR_WHO");
    await fireEvent.input(name, { target: { value: "  Meine Serie " } });
    await fireEvent.input(screen.getByLabelText("Jahr (optional)"), { target: { value: "1999" } });
    await fireEvent.click(screen.getByRole("button", { name: "Übernehmen" }));
    expect(onApply).toHaveBeenCalledWith({ kind: "series", title: "Meine Serie", year: 1999 });
  });

  it("Film ohne Jahr; leerer Titel ist gesperrt", async () => {
    const onApply = vi.fn();
    render(ManualMedia, { initialTitle: "", initialKind: "series", onApply });
    const button = screen.getByRole("button", { name: "Übernehmen" }) as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    await fireEvent.change(screen.getByLabelText("Art"), { target: { value: "movie" } });
    await fireEvent.input(screen.getByLabelText("Titel"), { target: { value: "Ein Film" } });
    await fireEvent.click(button);
    expect(onApply).toHaveBeenCalledWith({ kind: "movie", title: "Ein Film", year: null });
  });
});
