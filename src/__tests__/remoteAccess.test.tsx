import { beforeEach, describe, expect, it, vi } from "vitest";
import { fireEvent, render, screen, waitFor } from "@testing-library/react";

const mockState = {
  vault: { path: "/tmp/test-vault", name: "Test Vault", epoch: 1 },
};

vi.mock("../state/appStore", () => ({
  useAppState: () => mockState,
}));

const mockIpc = vi.hoisted(() => ({
  remoteGetStatus: vi.fn(),
  remoteSaveConfig: vi.fn(),
  remoteStartServer: vi.fn(),
  remoteStopServer: vi.fn(),
  remoteListCredentials: vi.fn(),
  remoteCreateCredential: vi.fn(),
  remoteRevokeCredential: vi.fn(),
  remoteRotateCredential: vi.fn(),
  remoteListSecurityEvents: vi.fn(),
}));

vi.mock("../api/ipc", () => ({
  ipc: mockIpc,
}));

import { RemoteAccessView } from "../components/RemoteAccessView";

const baseConfig = {
  enabled: false,
  bindAddr: "127.0.0.1",
  port: 47821,
  allowNetworkExposure: false,
  allowedOrigins: [],
  maxRequestsPerMin: 120,
  maxBodyBytes: 1_048_576,
  updatedMs: 0,
};

const sampleCred = {
  id: "cred_1",
  agentId: "claude-remote",
  displayName: "Claude Remote Agent",
  createdMs: 1_700_000_000_000,
  lastUsedMs: null,
  expiresMs: null,
  readFolders: ["Projects", "Daily"],
  writeFolders: ["Projects"],
  revoked: false,
  revokedMs: null,
  status: "active",
};

const sampleEvents = [
  {
    id: 1,
    tsMs: 1_700_000_002_000,
    actor: "unknown:unauthenticated",
    transport: "unknown",
    agentId: "unauthenticated",
    module: "remote_auth",
    action: "auth_failed",
    targetPath: null,
    decision: "deny",
    outcome: "invalid_token",
    detail: "transport=mcp-http",
  },
  {
    id: 2,
    tsMs: 1_700_000_001_000,
    actor: "mcp-http:claude-remote",
    transport: "mcp",
    agentId: "claude-remote",
    module: "knowledge",
    action: "read_note",
    targetPath: "Projects/hello.md",
    decision: "allow",
    outcome: "ok",
    detail: null,
  },
];

beforeEach(() => {
  vi.clearAllMocks();
  mockIpc.remoteGetStatus.mockResolvedValue({ config: baseConfig, server: null });
  mockIpc.remoteSaveConfig.mockImplementation(async (cfg) => cfg);
  mockIpc.remoteStartServer.mockResolvedValue({
    running: true,
    bindAddr: "127.0.0.1",
    port: 47821,
    endpointUrl: "http://127.0.0.1:47821",
    restBaseUrl: "http://127.0.0.1:47821/api/v1",
    openapiUrl: "http://127.0.0.1:47821/api/v1/openapi.json",
    mcpUrl: "http://127.0.0.1:47821/mcp",
    loopbackOnly: true,
    tlsEnabled: false,
    activeConnections: 0,
    activeMcpSessions: 0,
    lastError: null,
  });
  mockIpc.remoteStopServer.mockResolvedValue(undefined);
  mockIpc.remoteListCredentials.mockResolvedValue([sampleCred]);
  mockIpc.remoteCreateCredential.mockResolvedValue({
    metadata: { ...sampleCred, id: "cred_2" },
    secret: "sb_once_only_secret_value_1234567890abcdef",
  });
  mockIpc.remoteRotateCredential.mockResolvedValue({
    metadata: sampleCred,
    secret: "sb_rotated_secret_value_1234567890abcdef",
  });
  mockIpc.remoteRevokeCredential.mockResolvedValue({ ...sampleCred, revoked: true, status: "revoked" });
  mockIpc.remoteListSecurityEvents.mockResolvedValue(sampleEvents);
});

describe("RemoteAccessView", () => {
  it("shows safe defaults, TLS warning, starts/stops server, and gates non-loopback exposure", async () => {
    render(<RemoteAccessView />);

    expect(await screen.findByText(/Remote Access & Interoperability/i)).toBeTruthy();
    expect(screen.getByText(/Plain HTTP only:/i)).toBeTruthy();
    expect(screen.getByText("Stopped")).toBeTruthy();
    expect(screen.getByText("Localhost only")).toBeTruthy();

    // Non-loopback bind requires explicit confirmation
    fireEvent.change(screen.getByLabelText("Bind address"), {
      target: { value: "0.0.0.0" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Save configuration/i }));
    expect(await screen.findByText(/Confirm non-loopback exposure/i)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /Cancel/i }));

    // Start server
    fireEvent.change(screen.getByLabelText("Bind address"), {
      target: { value: "127.0.0.1" },
    });
    fireEvent.click(screen.getByRole("button", { name: /Start server/i }));
    await waitFor(() => expect(mockIpc.remoteStartServer).toHaveBeenCalledWith(1));
  });

  it("creates, rotates, revokes credentials and displays secret only once", async () => {
    render(<RemoteAccessView />);
    await screen.findByText("Claude Remote Agent");

    fireEvent.click(screen.getByRole("button", { name: /Create credential/i }));
    expect(await screen.findByText(/shown only once/i)).toBeTruthy();
    expect(screen.getByText("sb_once_only_secret_value_1234567890abcdef")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Dismiss/i }));
    expect(screen.queryByText("sb_once_only_secret_value_1234567890abcdef")).toBeNull();

    fireEvent.click(screen.getByRole("button", { name: /Rotate/i }));
    expect(await screen.findByText("sb_rotated_secret_value_1234567890abcdef")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Revoke/i }));
    await waitFor(() => expect(mockIpc.remoteRevokeCredential).toHaveBeenCalledWith("cred_1", 1));
  });

  it("switches integration snippets and filters security events", async () => {
    render(<RemoteAccessView />);
    await screen.findByText(/auth_failed/i);

    fireEvent.click(screen.getAllByRole("button", { name: /^rest$/i })[0]);
    expect(screen.getAllByText(/\/api\/v1\/openapi\.json/i).length).toBeGreaterThanOrEqual(2);

    fireEvent.click(screen.getByRole("button", { name: /^auth_failed$/i }));
    expect(screen.getByText(/remote_auth:auth_failed/i)).toBeTruthy();
    expect(screen.queryByText(/knowledge:read_note/i)).toBeNull();
  });

  it("surfaces load errors cleanly", async () => {
    mockIpc.remoteGetStatus.mockRejectedValueOnce(new Error("vault locked"));
    render(<RemoteAccessView />);
    expect(
      await screen.findByText(/Failed to load Remote Access state: Error: vault locked/i)
    ).toBeTruthy();
  });
});
