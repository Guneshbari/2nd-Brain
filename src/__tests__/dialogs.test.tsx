import { describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen } from "@testing-library/react";

const setShowShareDialog = vi.fn();

vi.mock("../state/appStore", () => ({
  useAppState: () => ({
    showShareDialog: true,
    setShowShareDialog,
    activeFile: { path: "Welcome.md", name: "Welcome.md", isDir: false },
  }),
}));

import { ShareDialog } from "../components/Dialogs";

describe("DialogFrame close controls", () => {
  it("closes on clicking the close cross button", () => {
    setShowShareDialog.mockClear();
    render(<ShareDialog />);
    const closeBtn = screen.getByRole("button", { name: "Close" });
    fireEvent.click(closeBtn);
    expect(setShowShareDialog).toHaveBeenCalledWith(false);
  });

  it("closes on pressing Escape", () => {
    setShowShareDialog.mockClear();
    render(<ShareDialog />);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(setShowShareDialog).toHaveBeenCalledWith(false);
  });
});
